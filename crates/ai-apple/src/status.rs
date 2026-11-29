use hotkey_ai::{Availability, BackendFailure, RawOutput, UnavailableReason};

pub(crate) const SUCCESS: i32 = 0;
const REFUSED: i32 = 10;
const NOT_READY: i32 = 11;
const MALFORMED: i32 = 13;
const OS_TOO_OLD: i32 = 15;

pub(crate) fn availability(code: i32) -> Availability {
    match code {
        0 => Availability::Available,
        2 => Availability::Unavailable(UnavailableReason::NotEnabled),
        3 => Availability::Unavailable(UnavailableReason::NotReady),
        _ => Availability::Unavailable(UnavailableReason::NotSupported),
    }
}

pub(crate) fn reply(status: i32, text: Option<String>) -> Result<RawOutput, BackendFailure> {
    match status {
        SUCCESS => text.map(RawOutput).ok_or(BackendFailure::Protocol),
        REFUSED => Err(BackendFailure::Refused),
        NOT_READY => Err(BackendFailure::Unavailable(UnavailableReason::NotReady)),
        MALFORMED => Err(BackendFailure::Protocol),
        OS_TOO_OLD => Err(BackendFailure::Unavailable(UnavailableReason::NotSupported)),
        _ => Err(BackendFailure::Transport),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn availability_codes_map_to_reasons() {
        assert_eq!(availability(0), Availability::Available);
        assert_eq!(
            availability(1),
            Availability::Unavailable(UnavailableReason::NotSupported)
        );
        assert_eq!(
            availability(2),
            Availability::Unavailable(UnavailableReason::NotEnabled)
        );
        assert_eq!(
            availability(3),
            Availability::Unavailable(UnavailableReason::NotReady)
        );
        assert_eq!(
            availability(4),
            Availability::Unavailable(UnavailableReason::NotSupported)
        );
    }

    #[test]
    fn success_needs_text() {
        assert_eq!(reply(0, Some("{}".into())), Ok(RawOutput("{}".into())));
        assert_eq!(reply(0, None), Err(BackendFailure::Protocol));
    }

    #[test]
    fn failures_carry_no_text() {
        assert_eq!(reply(10, None), Err(BackendFailure::Refused));
        assert_eq!(reply(13, None), Err(BackendFailure::Protocol));
        assert_eq!(reply(12, None), Err(BackendFailure::Transport));
        assert_eq!(reply(14, None), Err(BackendFailure::Transport));
        assert_eq!(reply(99, None), Err(BackendFailure::Transport));
        assert_eq!(
            reply(11, None),
            Err(BackendFailure::Unavailable(UnavailableReason::NotReady))
        );
        assert_eq!(
            reply(15, None),
            Err(BackendFailure::Unavailable(UnavailableReason::NotSupported))
        );
    }
}
