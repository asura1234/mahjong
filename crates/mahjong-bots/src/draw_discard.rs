//! Stage-1 baseline bot (`DrawDiscardBot` / 摸啥打啥).

use mahjong_types::{Action, DrawDiscardInput};

use crate::{Bot, BotError};

/// Stage-1 baseline bot (摸啥打啥): discards the newly drawn tile and passes optional claims.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DrawDiscardBot {
    accept_wins: bool,
}

impl DrawDiscardBot {
    /// Construct a pure 摸啥打啥 bot (`accept_wins = false`).
    pub const fn new() -> Self {
        Self { accept_wins: false }
    }

    /// Construct a `DrawDiscardBot` with configurable acceptance of legal win actions.
    pub const fn with_accept_wins(accept_wins: bool) -> Self {
        Self { accept_wins }
    }

    pub const fn accepts_wins(&self) -> bool {
        self.accept_wins
    }
}

impl Bot<DrawDiscardInput> for DrawDiscardBot {
    fn choose(&self, input: &DrawDiscardInput) -> Result<Action, BotError> {
        if input.legal.is_empty() {
            return Err(BotError::NoLegalAction);
        }
        if input.legal.len() == 1 {
            return Ok(input.legal[0].clone());
        }

        if self.accept_wins {
            for win_action in [Action::Win, Action::FlowerWin, Action::OpeningWin] {
                if input.legal.contains(&win_action) {
                    return Ok(win_action);
                }
            }
        }

        if let Some(drawn) = input.drawn {
            let discard_drawn = Action::Discard(drawn);
            if input.legal.contains(&discard_drawn) {
                return Ok(discard_drawn);
            }
        }

        if input.legal.contains(&Action::Pass) {
            return Ok(Action::Pass);
        }

        if let Some(min_handle) = input
            .legal
            .iter()
            .filter_map(|a| {
                if let Action::Discard(h) = a {
                    Some(*h)
                } else {
                    None
                }
            })
            .min()
        {
            return Ok(Action::Discard(min_handle));
        }

        Ok(input.legal[0].clone())
    }
}

#[cfg(test)]
mod tests {
    use mahjong_types::{SeatTileId, Suit};

    use super::*;

    #[test]
    fn discards_drawn_tile() {
        let bot = DrawDiscardBot::new();
        let input = DrawDiscardInput {
            drawn: Some(SeatTileId(7)),
            legal: vec![
                Action::Discard(SeatTileId(1)),
                Action::Discard(SeatTileId(7)),
                Action::Discard(SeatTileId(3)),
            ],
        };
        assert_eq!(bot.choose(&input), Ok(Action::Discard(SeatTileId(7))));
    }

    #[test]
    fn passes_optional_claims() {
        let bot = DrawDiscardBot::new();
        let input = DrawDiscardInput {
            drawn: None,
            legal: vec![
                Action::Pong(Some([SeatTileId(1), SeatTileId(2)])),
                Action::Pass,
                Action::Win,
            ],
        };
        assert_eq!(bot.choose(&input), Ok(Action::Pass));
    }

    #[test]
    fn picks_deterministic_lowest_discard_when_no_drawn_tile() {
        let bot = DrawDiscardBot::new();
        let input = DrawDiscardInput {
            drawn: None,
            legal: vec![
                Action::Discard(SeatTileId(9)),
                Action::Discard(SeatTileId(2)),
                Action::Discard(SeatTileId(5)),
            ],
        };
        assert_eq!(bot.choose(&input), Ok(Action::Discard(SeatTileId(2))));
    }

    #[test]
    fn picks_deterministic_fallback_for_setup_actions() {
        let bot = DrawDiscardBot::new();
        let input = DrawDiscardInput {
            drawn: None,
            legal: vec![
                Action::ChooseMissingSuit(Suit::Wan),
                Action::ChooseMissingSuit(Suit::Tong),
            ],
        };
        assert_eq!(bot.choose(&input), Ok(Action::ChooseMissingSuit(Suit::Wan)));
    }

    #[test]
    fn returns_error_on_empty_legal() {
        let bot = DrawDiscardBot::new();
        let input = DrawDiscardInput {
            drawn: None,
            legal: vec![],
        };
        assert_eq!(bot.choose(&input), Err(BotError::NoLegalAction));
    }
}
