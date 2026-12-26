pub use phoenix_voice_session::roster::{forget, is_net};

use std::collections::HashMap;

use phoenix_voice_session::roster;

use crate::app::PhoenixApp;
use crate::model::Id;

fn call_target(app: &PhoenixApp) -> Option<(Id, Option<Id>)> {
    let ch = app.vc.voice_channel?;
    Some((ch, app.channels.get(&ch)?.guild))
}

fn dm_on_clients(call_users: &mut HashMap<Id, Vec<Id>>, ch: Id, me: Id, users: &[Id], connected: bool) -> bool {
    let mut changed = false;
    for &u in users.iter().filter(|u| **u != me) {
        if connected {
            let entry = call_users.entry(ch).or_default();
            if !entry.contains(&u) {
                entry.push(u);
                roster::insert(u);
                changed = true;
            }
        } else if roster::remove(u) {
            if let Some(list) = call_users.get_mut(&ch) {
                list.retain(|x| *x != u);
                if list.is_empty() {
                    call_users.remove(&ch);
                }
            }
            changed = true;
        }
    }
    changed
}

fn dm_reapply(call_users: &mut HashMap<Id, Vec<Id>>, ch: Id, net: &[Id]) {
    if net.is_empty() {
        return;
    }
    let entry = call_users.entry(ch).or_default();
    for &u in net {
        if !entry.contains(&u) {
            entry.push(u);
        }
    }
}

fn dm_reset(call_users: &mut HashMap<Id, Vec<Id>>, ch: Id, net: &[Id]) {
    if let Some(list) = call_users.get_mut(&ch) {
        list.retain(|u| !net.contains(u));
        if list.is_empty() {
            call_users.remove(&ch);
        }
    }
}

pub fn on_clients(app: &mut PhoenixApp, users: &[Id], connected: bool) -> bool {
    let Some((ch, guild)) = call_target(app) else { return false };
    let me = app.me.id;
    let Some(guild) = guild else {
        return dm_on_clients(&mut app.parity.call_users, ch, me, users, connected);
    };
    let mut changed = false;
    let mut fetch = Vec::new();
    for &u in users.iter().filter(|u| **u != me) {
        if connected {
            if app.channels.get(&ch).is_some_and(|c| c.voice_users.contains(&u)) {
                continue;
            }
            for c in app.channels.values_mut().filter(|c| c.guild == Some(guild)) {
                c.voice_users.retain(|x| *x != u);
            }
            if let Some(c) = app.channels.get_mut(&ch) {
                c.voice_users.push(u);
            }
            app.vc.pending_voice.remove(&u);
            roster::insert(u);
            if !app.users.contains_key(&u) {
                fetch.push(u);
            }
            changed = true;
        } else if roster::remove(u) {
            if let Some(c) = app.channels.get_mut(&ch) {
                c.voice_users.retain(|x| *x != u);
            }
            changed = true;
        }
    }
    if !fetch.is_empty() {
        app.backend.request_feed_members(guild, fetch);
    }
    changed
}

pub fn reapply(app: &mut PhoenixApp) {
    let Some((ch, guild)) = call_target(app) else { return };
    let net = roster::all();
    if guild.is_some() {
        if let Some(c) = app.channels.get_mut(&ch) {
            for u in net {
                if !c.voice_users.contains(&u) {
                    c.voice_users.push(u);
                }
            }
        }
    } else {
        dm_reapply(&mut app.parity.call_users, ch, &net);
    }
}

pub fn reset(app: &mut PhoenixApp) {
    let net = roster::drain();
    let Some((ch, guild)) = call_target(app) else { return };
    if guild.is_some() {
        if let Some(c) = app.channels.get_mut(&ch) {
            c.voice_users.retain(|u| !net.contains(u));
        }
    } else {
        dm_reset(&mut app.parity.call_users, ch, &net);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dm_roster_tracks_net_participants() {
        let _ = roster::drain();
        let ch = Id(100);
        let me = Id(1);
        let gateway_user = Id(2);
        let net_user = Id(3);
        let mut call_users = HashMap::from([(ch, vec![gateway_user])]);

        assert!(dm_on_clients(&mut call_users, ch, me, &[me, net_user], true));
        assert_eq!(call_users.get(&ch), Some(&vec![gateway_user, net_user]));
        assert!(!dm_on_clients(&mut call_users, ch, me, &[net_user], true));

        // Non-net users are untouched on disconnect; net-tracked users are removed.
        assert!(!dm_on_clients(&mut call_users, ch, me, &[gateway_user], false));
        assert_eq!(call_users.get(&ch), Some(&vec![gateway_user, net_user]));
        assert!(dm_on_clients(&mut call_users, ch, me, &[net_user], false));
        assert_eq!(call_users.get(&ch), Some(&vec![gateway_user]));

        // Reapply and reset only manage net-tracked users.
        assert!(dm_on_clients(&mut call_users, ch, me, &[net_user], true));
        call_users.remove(&ch);
        dm_reapply(&mut call_users, ch, &roster::all());
        assert_eq!(call_users.get(&ch), Some(&vec![net_user]));

        let net = roster::drain();
        dm_reset(&mut call_users, ch, &net);
        assert!(!call_users.contains_key(&ch));
    }
}
