use playdqmj1_core::proto::ShownEvent;
use playdqmj1_core::sim::{ChangeSource, Effect, LogEvent, LossCause, Outline};

pub(crate) fn follows_another(events: &[ShownEvent], rank: usize) -> bool {
    let Some((before, [event, after @ ..])) = events.split_at_checked(rank) else {
        return false;
    };
    let Some(&last) = before.last() else {
        return false;
    };
    if is_item_used(last) {
        return names_an_action(*event) || after.iter().copied().any(names_an_action);
    }
    match *event {
        ShownEvent::Told(LogEvent::ActionStarted { .. }) => true,
        ShownEvent::Told(LogEvent::ActionLost { .. }) => {
            let earlier = before.len().checked_sub(2).map(|at| before[at]);
            !announces_a_loss(earlier, last, Some(event))
        }
        event => announces_a_loss(Some(last), event, after.first()),
    }
}

fn announces_a_loss(
    before: Option<ShownEvent>,
    event: ShownEvent,
    after: Option<&ShownEvent>,
) -> bool {
    let Some(ShownEvent::Told(LogEvent::ActionLost { actor, .. })) = after else {
        return false;
    };
    match event {
        ShownEvent::Told(LogEvent::MpChanged {
            target,
            source: ChangeSource::Cost,
            ..
        }) => {
            let paid_for = |event| match event {
                ShownEvent::Told(LogEvent::ActionStarted { actor, .. }) => actor == target,
                _ => false,
            };
            target == *actor && !before.is_some_and(paid_for)
        }
        ShownEvent::Told(LogEvent::EffectLost {
            target,
            effect: Effect::Paralysis | Effect::Sleep | Effect::Confusion | Effect::Pinned,
            cause: LossCause::Expired,
        }) => target == *actor,
        _ => false,
    }
}

const fn is_item_used(event: ShownEvent) -> bool {
    matches!(
        event,
        ShownEvent::Told(LogEvent::ItemUsed { .. })
            | ShownEvent::Outlined(Outline::ItemUsed { .. })
    )
}

const fn names_an_action(event: ShownEvent) -> bool {
    is_item_used(event)
        || matches!(
            event,
            ShownEvent::Told(LogEvent::ActionStarted { .. } | LogEvent::ActionLost { .. })
        )
}
