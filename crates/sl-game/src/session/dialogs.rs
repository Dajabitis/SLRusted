//! DialogStateReporting.OnMessageReceived keeps one report per player and dialog size.
use super::Session;
use sl_net::ConnectionId;

pub const MESSAGE: &str = "Dialogs.DialogStateMessage";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Report {
    visual: u8,
    // Current width, current height, target width, target height.
    dimensions: [u16; 4],
}

pub(super) type Reports = [Option<Report>; 2];

fn receive(reports: &mut Reports, payload: &[u8]) -> bool {
    let Some((&header, bytes)) = payload.split_first() else {
        return false;
    };
    let fields = header >> 4;
    if bytes.len() != 2 * fields.count_ones() as usize {
        return false;
    }
    let slot = &mut reports[usize::from(header & 1)];
    let visual = (header >> 1) & 7;
    // DialogVisualState.Closing is the last valid state. A delta needs a baseline.
    if visual > 5 || (slot.is_none() && fields != 15) {
        return true;
    }
    let report = slot.get_or_insert_default();
    report.visual = visual;
    let (chunks, _) = bytes.as_chunks::<2>();
    let mut values = chunks.iter();
    for (i, dimension) in report.dimensions.iter_mut().enumerate() {
        if fields & (1 << i) != 0
            && let Some(pair) = values.next()
        {
            *dimension = u16::from_le_bytes([pair[0], pair[1]]);
        }
    }
    true
}

impl Session {
    pub fn on_dialog_state(
        &mut self,
        conn: ConnectionId,
        has_player: bool,
        payload: &[u8],
    ) -> bool {
        if has_player {
            receive(self.dialogs.entry(conn).or_default(), payload)
        } else {
            receive(&mut [None; 2], payload)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_baseline_and_sparse_updates_are_independent() {
        let mut reports = [None; 2];
        assert!(receive(&mut reports, &[0x11, 5, 0]));
        assert_eq!(reports, [None; 2]);
        assert!(receive(&mut reports, &[0xf1, 0, 4, 1, 0, 2, 0, 3, 0]));
        assert!(receive(&mut reports, &[0xab, 7, 0, 0, 2]));
        assert_eq!(
            reports,
            [
                None,
                Some(Report {
                    visual: 5,
                    dimensions: [1024, 7, 2, 512]
                })
            ]
        );
        let before = reports;
        assert!(receive(&mut reports, &[0x0d]));
        assert!(!receive(&mut reports, &[]));
        assert!(!receive(&mut reports, &[0x11, 0]));
        assert!(!receive(&mut reports, &[1, 0]));
        assert_eq!(reports, before);
    }
}
