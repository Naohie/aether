use std::{cell::Cell, collections::HashMap};

use gpui::{Entity, Pixels, Point, SharedString};
use gpui_component::input::InputState;

use crate::model::{Id, Presence};
pub use phoenix_backend::types::presence::{Activity, ActivityKind, Badge, BadgeCatalog, Connection, ListEntry, Profile};

pub use phoenix_backend::types::presence::{EMBEDDED_FLAG, XBOX_APPLICATION_ID};

pub use phoenix_profile_ui::status_picker::status_label;

pub use phoenix_backend::snowflake_time;
pub use crate::discord_backend::presence_parse::{s, asset_url, parse_activity, parse_activities, summary, status_str, list_rows, catalog_badge_id, apply_badge_catalog, connection_url, parse_connections, profile_from_api, sku_of, look_skus};
pub use crate::discord_backend::presence_parse::{iso_to_unix, ranges_for};

pub fn format_date(ts: i64) -> SharedString {
    chrono::DateTime::from_timestamp(ts, 0).map(|d| crate::i18n::medium_date(d.with_timezone(&chrono::Local).date_naive())).unwrap_or_default().into()
}

pub struct Popout {
    pub user: Id,
    pub guild: Option<Id>,
    pub at: Point<Pixels>,
    pub anchor: Option<gpui::Bounds<Pixels>>,
    pub beside: Option<gpui::Bounds<Pixels>>,
    pub note: Entity<InputState>,
    pub _sub: gpui::Subscription,
}

pub use phoenix_server_pages_ui::tag_popout::TagPopout;

#[derive(Clone, Copy)]
pub(crate) enum ProfileRequestState {
    Loading,
    Failed(std::time::Instant),
}

#[derive(Default)]
pub struct People {
    pub lists: HashMap<Id, Vec<ListEntry>>,
    pub activities: HashMap<Id, Vec<Activity>>,
    pub profiles: HashMap<Id, Profile>,
    pub(crate) profile_requests: std::cell::RefCell<HashMap<Id, ProfileRequestState>>,
    pub popout: Option<Popout>,
    pub tag_popout: Option<TagPopout>,
    pub modal: Option<Id>,
    pub status_picker: bool,
    pub custom_input: Option<Entity<InputState>>,
    pub custom_sub: Option<gpui::Subscription>,
    pub custom_status: Option<SharedString>,
    pub requested: Cell<(Id, usize)>,
    pub thread_lists: HashMap<Id, Vec<ListEntry>>,
    pub thread_requested: std::cell::RefCell<std::collections::HashSet<Id>>,
    pub feed_requested: std::cell::RefCell<std::collections::HashSet<(Id, Id)>>,
}

impl People {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn on_presence(&mut self, user: Id, p: Presence) -> bool {
        let mut changed = false;
        for rows in self.lists.values_mut() {
            for r in rows.iter_mut() {
                if let ListEntry::Member(m, _) = r
                    && m.user == user
                    && m.presence != p
                {
                    m.presence = p;
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn relocalize(&mut self) {
        for rows in self.lists.values_mut() {
            for r in rows.iter_mut() {
                if let ListEntry::Member(m, _) = r
                    && let Some(acts) = self.activities.get(&m.user)
                {
                    m.activity = summary(acts);
                }
            }
        }
    }

    pub fn on_activities(&mut self, user: Id, acts: Vec<Activity>) -> bool {
        let sum = summary(&acts);
        let mut changed = false;
        for rows in self.lists.values_mut() {
            for r in rows.iter_mut() {
                if let ListEntry::Member(m, _) = r
                    && m.user == user
                    && m.activity != sum
                {
                    m.activity = sum.clone();
                    changed = true;
                }
            }
        }
        if acts.is_empty() {
            changed |= self.activities.remove(&user).is_some();
        } else if self.activities.get(&user) != Some(&acts) {
            self.activities.insert(user, acts);
            changed = true;
        }
        changed
    }

    pub fn any_overlay(&self) -> bool {
        self.popout.is_some() || self.modal.is_some() || self.status_picker
    }

    pub fn close_overlays(&mut self) {
        crate::ui::profile_toolbar::reset();
        self.popout = None;
        self.tag_popout = None;
        self.modal = None;
        self.status_picker = false;
        self.custom_sub = None;
        self.custom_input = None;
    }

    pub fn prune(&mut self, keep_users: &std::collections::HashSet<Id>, keep_guilds: &std::collections::HashSet<Id>) {
        const MAX_PROFILES: usize = 128;
        const MAX_PROFILE_REQUESTS: usize = 256;
        const MAX_ACTIVITIES: usize = 512;
        const MAX_THREAD_LISTS: usize = 16;
        const MAX_REQUESTED_SETS: usize = 256;
        const FAILED_TTL: std::time::Duration = std::time::Duration::from_secs(60);

        let popout_user = self.popout.as_ref().map(|p| p.user);
        let modal_user = self.modal;
        let is_pinned_user = |u: &Id| keep_users.contains(u) || popout_user == Some(*u) || modal_user == Some(*u);

        if self.profiles.len() > MAX_PROFILES {
            let mut drop_n = self.profiles.len() - MAX_PROFILES;
            let candidates: Vec<Id> = self
                .profiles
                .keys()
                .copied()
                .filter(|u| !is_pinned_user(u))
                .take(drop_n)
                .collect();
            for u in candidates {
                if self.profiles.remove(&u).is_some() {
                    drop_n -= 1;
                }
            }
            if drop_n > 0 {
                // Keep pinned overlay users first if even pinned exceeds cap.
                let extra: Vec<Id> = self
                    .profiles
                    .keys()
                    .copied()
                    .filter(|u| popout_user != Some(*u) && modal_user != Some(*u))
                    .take(drop_n)
                    .collect();
                for u in extra {
                    self.profiles.remove(&u);
                }
            }
            self.profiles.shrink_to_fit();
        }

        {
            let mut reqs = self.profile_requests.borrow_mut();
            if reqs.len() > MAX_PROFILE_REQUESTS {
                let now = std::time::Instant::now();
                reqs.retain(|u, st| {
                    keep_users.contains(u)
                        || match st {
                            ProfileRequestState::Loading => true,
                            ProfileRequestState::Failed(at) => now.duration_since(*at) < FAILED_TTL,
                        }
                });
                if reqs.len() > MAX_PROFILE_REQUESTS {
                    let excess = reqs.len() - MAX_PROFILE_REQUESTS;
                    let drop_keys: Vec<Id> = reqs
                        .iter()
                        .filter(|(u, st)| !keep_users.contains(u) && !matches!(st, ProfileRequestState::Loading))
                        .map(|(u, _)| *u)
                        .take(excess)
                        .collect();
                    for k in drop_keys {
                        reqs.remove(&k);
                    }
                }
                reqs.shrink_to_fit();
            }
        }

        if self.activities.len() > MAX_ACTIVITIES {
            let excess = self.activities.len() - MAX_ACTIVITIES;
            let drop_keys: Vec<Id> = self.activities.keys().copied().filter(|u| !is_pinned_user(u)).take(excess).collect();
            for k in drop_keys {
                self.activities.remove(&k);
            }
            self.activities.shrink_to_fit();
        }

        if !keep_guilds.is_empty() {
            let before = self.lists.len();
            self.lists.retain(|g, _| keep_guilds.contains(g));
            if self.lists.len() != before {
                self.lists.shrink_to_fit();
            }
        }

        if self.thread_lists.len() > MAX_THREAD_LISTS {
            let excess = self.thread_lists.len() - MAX_THREAD_LISTS;
            let drop_keys: Vec<Id> = self.thread_lists.keys().copied().take(excess).collect();
            for k in drop_keys {
                self.thread_lists.remove(&k);
            }
            self.thread_lists.shrink_to_fit();
        }

        {
            let mut tr = self.thread_requested.borrow_mut();
            if tr.len() > MAX_REQUESTED_SETS {
                tr.clear();
                tr.shrink_to_fit();
            }
        }
        {
            let mut fr = self.feed_requested.borrow_mut();
            if fr.len() > MAX_REQUESTED_SETS {
                fr.clear();
                fr.shrink_to_fit();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(format_date(1_420_070_400).as_ref(), "Jan 1, 2015");
    }

    #[test]
    fn prune_enforces_caps_and_keeps_pinned_users_and_guilds() {
        let mut people = People::default();
        let pinned_user = Id(10);
        let pinned_guild = Id(20);
        let keep_users: std::collections::HashSet<Id> = [pinned_user].into_iter().collect();
        let keep_guilds: std::collections::HashSet<Id> = [pinned_guild].into_iter().collect();

        people.profiles.insert(pinned_user, Profile::default());
        for i in 100..400u64 {
            people.profiles.insert(Id(i), Profile::default());
            people.activities.insert(Id(i), Vec::new());
            people.profile_requests.borrow_mut().insert(
                Id(i),
                ProfileRequestState::Failed(std::time::Instant::now() - std::time::Duration::from_secs(120)),
            );
        }
        people.activities.insert(pinned_user, Vec::new());
        people.lists.insert(pinned_guild, Vec::new());
        people.lists.insert(Id(999), Vec::new());
        for t in 0..30u64 {
            people.thread_lists.insert(Id(t), Vec::new());
        }
        for i in 0..300u64 {
            people.thread_requested.borrow_mut().insert(Id(i));
            people.feed_requested.borrow_mut().insert((Id(i), Id(i + 1)));
        }

        people.prune(&keep_users, &keep_guilds);

        assert!(people.profiles.len() <= 128);
        assert!(people.profiles.contains_key(&pinned_user));
        assert!(people.activities.contains_key(&pinned_user));
        assert!(people.profile_requests.borrow().len() <= 256);
        assert_eq!(people.lists.len(), 1);
        assert!(people.lists.contains_key(&pinned_guild));
        assert!(people.thread_lists.len() <= 16);
        assert!(people.thread_requested.borrow().is_empty());
        assert!(people.feed_requested.borrow().is_empty());
    }
}
