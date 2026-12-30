use std::collections::HashMap;

use phoenix_model::{Channel, ChannelKind, Id};

pub fn is_trap(channels: &HashMap<Id, Channel>, id: Id) -> bool {
    phoenix_api::trap::is_trap(id.0) || channels.get(&id).is_some_and(|c| phoenix_api::trap::trap_text(&c.name, c.topic.as_deref()))
}

pub fn guild_target(
    channels: &HashMap<Id, Channel>,
    guild_channels: &HashMap<Id, Vec<Id>>,
    last_channel: &HashMap<Option<Id>, Id>,
    guild: Option<Id>,
    lurking: bool,
) -> Option<Id> {
    let open = |id: &Id| !is_trap(channels, *id);
    if let Some(g) = guild.filter(|_| lurking) {
        return guild_channels.get(&g)?.iter().copied().filter(open).find(|id| {
            channels.get(id).is_some_and(|c| matches!(c.kind, ChannelKind::Text | ChannelKind::Announcement | ChannelKind::Forum))
        });
    }
    last_channel
        .get(&guild)
        .copied()
        .filter(|id| {
            open(id)
                && channels
                    .get(id)
                    .is_some_and(|c| c.guild == guild && !matches!(c.kind, ChannelKind::Voice | ChannelKind::Stage))
        })
        .or_else(|| {
        let l = guild_channels.get(&guild?)?;
        l.iter()
            .copied()
            .filter(open)
            .find(|id| {
                matches!(channels[id].kind, ChannelKind::Text | ChannelKind::Announcement)
                    && matches!(channels[id].name.to_lowercase().as_str(), "general" | "général")
            })
            .or_else(|| l.iter().copied().filter(open).find(|id| channels[id].kind == ChannelKind::Text))
            .or_else(|| l.iter().copied().filter(open).find(|id| matches!(channels[id].kind, ChannelKind::Announcement | ChannelKind::Forum)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(id: u64, guild: Option<u64>, name: &str, kind: ChannelKind) -> Channel {
        Channel {
            id: Id(id),
            guild: guild.map(Id),
            parent: None,
            name: name.to_owned().into(),
            topic: None,
            kind,
            position: 0,
            unread: false,
            muted: false,
            mentions: 0,
            voice_users: Vec::new(),
        }
    }

    #[test]
    fn ignores_voice_and_stage_in_last_channel() {
        let g = Id(10);
        let text = Id(100);
        let general = Id(101);
        let voice = Id(102);
        let stage = Id(103);
        let dm = Id(200);

        let mut channels = HashMap::new();
        channels.insert(text, mk(text.0, Some(g.0), "chat", ChannelKind::Text));
        channels.insert(general, mk(general.0, Some(g.0), "general", ChannelKind::Text));
        channels.insert(voice, mk(voice.0, Some(g.0), "vc", ChannelKind::Voice));
        channels.insert(stage, mk(stage.0, Some(g.0), "stage", ChannelKind::Stage));
        channels.insert(dm, mk(dm.0, None, "friend", ChannelKind::Text));

        let mut guild_channels = HashMap::new();
        guild_channels.insert(g, vec![text, general, voice, stage]);

        let mut last = HashMap::new();
        last.insert(Some(g), voice);
        assert_eq!(guild_target(&channels, &guild_channels, &last, Some(g), false), Some(general));

        last.insert(Some(g), stage);
        assert_eq!(guild_target(&channels, &guild_channels, &last, Some(g), false), Some(general));

        last.insert(Some(g), text);
        assert_eq!(guild_target(&channels, &guild_channels, &last, Some(g), false), Some(text));

        last.insert(None, dm);
        assert_eq!(guild_target(&channels, &guild_channels, &last, None, false), Some(dm));
    }
}
