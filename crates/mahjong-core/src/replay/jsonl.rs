//! One newline-terminated UTF-8 value per record. Streams belong to the host.
use crate::{game::VERSION, Game};
use mahjong_types::*;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::io::{BufRead, Write};
use HistoryError::*;

pub struct ReplayJsonl;
type ResultOf<T> = Result<T, HistoryError>;

#[derive(Serialize, Deserialize)]
struct Archive {
    format_version: u32,
    engine_version: String,
    game_id: GameId,
    source: GameSource,
    view: RecordView,
    ruleset: String,
    seats: Vec<StartingSeat>,
    sorting: SeatMap<SortPlan>,
    active_branch: BranchId,
    branches: Vec<BranchMeta>,
    resume_point: ReplayPoint,
    last_durable_sequence: EventId,
    status: GameStatus,
    events: Vec<Event>,
}
#[derive(Serialize)]
struct SeatExport {
    view: RecordView,
    #[serde(flatten)]
    record: SeatRecord,
}
#[derive(Deserialize)]
struct Header {
    format_version: Option<u32>,
    view: Option<RecordView>,
    seat: Option<SeatId>,
}
fn io(e: std::io::Error) -> HistoryError {
    Io(e.to_string())
}
fn write(out: &mut impl Write, v: &impl Serialize) -> ResultOf<()> {
    serde_json::to_writer(&mut *out, v).map_err(|e| Io(e.to_string()))?;
    out.write_all(b"\n").map_err(io)
}
fn line(src: &mut impl BufRead, n: u64) -> ResultOf<Option<Vec<u8>>> {
    let mut data = vec![];
    if src.read_until(b'\n', &mut data).map_err(io)? == 0 {
        return Ok(None);
    }
    if data.last() != Some(&b'\n') {
        return Err(InvalidLine(n));
    }
    Ok(Some(data))
}
fn parse<T: DeserializeOwned>(data: &[u8], n: u64) -> ResultOf<T> {
    serde_json::from_slice(data).map_err(|_| InvalidLine(n))
}
fn version(v: u32) -> ResultOf<()> {
    if v != HISTORY_FORMAT_VERSION {
        Err(UnsupportedVersion(v))
    } else {
        Ok(())
    }
}
fn header(data: &[u8], n: u64, seat: bool) -> ResultOf<()> {
    let h: Header = parse(data, n)?;
    if h.seat.is_some() != seat
        || matches!(h.view, Some(RecordView::Seat(_))) && !seat
        || seat
            && h.view
                .is_some_and(|view| Some(view) != h.seat.map(RecordView::Seat))
    {
        return Err(WrongView);
    }
    if let Some(v) = h.format_version {
        version(v)?;
    }
    Ok(())
}
fn verify(record: &FullRecord) -> ResultOf<Game> {
    let m = &record.meta;
    if m.view != RecordView::Full {
        return Err(WrongView);
    }
    version(m.format_version)?;
    let game = Game::replay(record, m.resume_point).map_err(|_| BrokenSequence)?;
    // Verify inactive continuations too. They remain usable for subsequent
    // rewinds, even if the current cursor predates the last durable event.
    for e in record.events.iter().rev().take(1).chain(
        record
            .events
            .windows(2)
            .filter(|pair| pair[0].branch != pair[1].branch)
            .map(|pair| &pair[0]),
    ) {
        if e.sequence != m.resume_point.sequence {
            Game::replay(
                record,
                ReplayPoint {
                    hand: e.hand,
                    branch: e.branch,
                    sequence: e.sequence,
                },
            )
            .map_err(|_| BrokenSequence)?;
        }
    }
    Ok(game)
}
fn seat_check(r: &SeatRecord) -> ResultOf<()> {
    version(r.format_version)?;
    let count = r.ruleset.seat_count();
    if r.engine_version != VERSION
        || !count.contains(r.seat)
        || r.seats.len() != count.as_usize()
        || !count.seats().all(|p| r.seats.iter().any(|v| v.seat == p))
        || !matches!(r.events.first(), Some(VisibleEvent::OwnDeal(_)))
    {
        return Err(InvalidLine(1));
    }
    Ok(())
}
fn position_check(start: &SavedPosition) -> ResultOf<()> {
    version(start.snapshot.format_version)?;
    if start.at != start.snapshot.cursor
        || start.source.game_id != start.snapshot.game_id
        || start.snapshot.pending_window.is_none()
    {
        return Err(InvalidPosition);
    }
    Game::restore(start.snapshot.clone())
        .map(|_| ())
        .map_err(|_| InvalidPosition)
}
impl ReplayJsonl {
    pub fn write_events(out: &mut impl Write, events: &[Event]) -> ResultOf<()> {
        for e in events {
            write(out, e)?;
        }
        Ok(())
    }
    pub fn read_local(meta: &GameMeta, mut src: impl BufRead) -> ResultOf<FullRecord> {
        if meta.view != RecordView::Full {
            return Err(WrongView);
        }
        version(meta.format_version)?;
        let mut events = vec![];
        for n in 1..=meta.last_durable_sequence.0 {
            let data = line(&mut src, n)?.ok_or(BrokenSequence)?;
            header(&data, n, false)?;
            let event: Event = parse(&data, n)?;
            if event.sequence.0 != n {
                return Err(BrokenSequence);
            }
            events.push(event);
        }
        let record = FullRecord {
            meta: meta.clone(),
            events,
        };
        verify(&record)?;
        Ok(record)
    }
    pub fn write_game(
        out: &mut impl Write,
        record: &FullRecord,
        catalog: &ArchiveCatalog,
    ) -> ResultOf<()> {
        verify(record)?;
        let m = &record.meta;
        let ruleset = ArchiveCatalog::key_for(&m.ruleset);
        if catalog.get(&ruleset) != Some(&m.ruleset) {
            return Err(MissingDefinition(ruleset));
        }
        write(
            out,
            &Archive {
                format_version: m.format_version,
                engine_version: m.engine_version.clone(),
                game_id: m.game_id.clone(),
                source: m.source,
                view: m.view,
                ruleset,
                seats: m.seats.clone(),
                sorting: m.sorting.clone(),
                active_branch: m.active_branch,
                branches: m.branches.clone(),
                resume_point: m.resume_point,
                last_durable_sequence: m.last_durable_sequence,
                status: m.status.clone(),
                events: record.events.clone(),
            },
        )
    }
    pub fn read_game(
        src: &mut impl BufRead,
        catalog: &ArchiveCatalog,
    ) -> ResultOf<Option<FullRecord>> {
        let Some(data) = line(src, 1)? else {
            return Ok(None);
        };
        header(&data, 1, false)?;
        let a: Archive = parse(&data, 1)?;
        let ruleset = catalog
            .get(&a.ruleset)
            .filter(|r| ArchiveCatalog::key_for(r) == a.ruleset)
            .cloned()
            .ok_or(MissingDefinition(a.ruleset))?;
        let record = FullRecord {
            meta: GameMeta {
                format_version: a.format_version,
                engine_version: a.engine_version,
                game_id: a.game_id,
                source: a.source,
                view: a.view,
                ruleset,
                seats: a.seats,
                sorting: a.sorting,
                active_branch: a.active_branch,
                branches: a.branches,
                resume_point: a.resume_point,
                last_durable_sequence: a.last_durable_sequence,
                status: a.status,
            },
            events: a.events,
        };
        verify(&record)?;
        Ok(Some(record))
    }
    pub fn write_seat(out: &mut impl Write, record: &FullRecord, seat: SeatId) -> ResultOf<()> {
        let mut game = verify(record)?;
        let access = game.bind_seats();
        let events = game
            .view(access.get(seat).ok_or(WrongView)?)
            .map_err(|_| WrongView)?
            .history;
        let m = &record.meta;
        write(
            out,
            &SeatExport {
                view: RecordView::Seat(seat),
                record: SeatRecord {
                    format_version: m.format_version,
                    engine_version: m.engine_version.clone(),
                    game_id: m.game_id.clone(),
                    seat,
                    ruleset: m.ruleset.clone(),
                    seats: m.seats.clone(),
                    events,
                },
            },
        )
    }
    pub fn read_seat(src: &mut impl BufRead) -> ResultOf<Option<SeatRecord>> {
        let Some(data) = line(src, 1)? else {
            return Ok(None);
        };
        header(&data, 1, true)?;
        let record = parse(&data, 1)?;
        seat_check(&record)?;
        Ok(Some(record))
    }
    pub fn write_position(out: &mut impl Write, start: &SavedPosition) -> ResultOf<()> {
        position_check(start)?;
        write(out, start)
    }
    pub fn read_position(src: &mut impl BufRead) -> ResultOf<Option<SavedPosition>> {
        let Some(data) = line(src, 1)? else {
            return Ok(None);
        };
        header(&data, 1, false)?;
        let start = parse(&data, 1)?;
        position_check(&start)?;
        Ok(Some(start))
    }
}
