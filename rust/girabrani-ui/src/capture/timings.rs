//! Optional frame diagnostics for the capture build.
use super::{App, State};
use rune::FrameObservation as Event;
use std::{cell::RefCell, path::PathBuf, rc::Rc, time::Instant};

// The display's presentation history alone cannot distinguish slow UI work
// from a late wakeup or a blocked swapchain. Only attach the observer for a
// diagnostic run. In particular, keep file I/O out of the measured frames.
#[derive(Default, Clone, Copy)]
struct FrameTiming {
    at: Option<Instant>,
    update_ms: Option<f64>,
    encode_ms: Option<f64>,
    image: Option<std::time::Duration>,
    worker: Option<std::time::Duration>,
    submit: Option<std::time::Duration>,
    present: Option<std::time::Duration>,
    gpu_us: Option<u32>,
    calls: Option<u16>,
    passes: Option<u8>,
}

pub(super) struct Trace {
    path: PathBuf,
    start: Instant,
    samples: Rc<RefCell<Vec<FrameTiming>>>,
}

pub(super) fn attach(
    app: App<State>,
    start: Instant,
    steps: usize,
    hold: bool,
) -> (App<State>, Option<Trace>) {
    let Some(path) = std::env::var_os("GIRABRANI_FRAME_TIMINGS").filter(|_| !hold) else {
        return (app, None);
    };
    // A redraw can be skipped or repeat an offset. Leave room for extra
    // attempts but keep the allocation bounded if the window is obscured.
    let rows = Rc::new(RefCell::new(vec![FrameTiming::default(); steps + 128]));
    let trace = Trace {
        path: path.into(),
        start,
        samples: Rc::clone(&rows),
    };
    let app = app.on_frame_observation_when(rune::FrameGate::new(true), move |event| {
        // Worker and GPU timings arrive after their UI frame.
        let seq = match event {
            Event::Encoded(f) => f.seq(),
            Event::Acquire(a) => a.seq,
            Event::PresentWorker(w) => w.seq,
            Event::GpuTime(g) => g.seq,
            _ => return,
        };
        let mut rows = rows.borrow_mut();
        let Some(row) = rows.get_mut(seq as usize) else {
            return;
        };
        match event {
            Event::Encoded(f) => {
                row.at = Some(f.at());
                row.update_ms = f.update_ms();
                row.encode_ms = f.encode_ms();
                if let Some(stats) = f.gpu_stats() {
                    row.calls = Some(stats.draw_calls);
                    row.passes = Some(stats.render_passes);
                    row.gpu_us = stats.gpu_us.or(row.gpu_us);
                }
            }
            Event::Acquire(a) => {
                row.image = a.image_wait.map(|span| span.duration);
                row.worker = a.prev_worker_wait.map(|span| span.duration);
            }
            Event::PresentWorker(w) => {
                row.submit = w.submit.map(|span| span.duration);
                row.present = w.present.map(|span| span.duration);
            }
            Event::GpuTime(g) => row.gpu_us = Some(g.gpu_us),
            _ => {}
        }
    });
    (app, Some(trace))
}

impl Trace {
    pub(super) fn save(&self) {
        let result = std::fs::File::create(&self.path).and_then(|file| {
            write_csv(
                std::io::BufWriter::new(file),
                self.start,
                &self.samples.borrow(),
            )
        });
        if let Err(error) = result {
            eprintln!(
                "Could not write frame timings to {}: {error}",
                self.path.display()
            );
        }
    }
}

fn write_csv(
    mut out: impl std::io::Write,
    start: Instant,
    samples: &[FrameTiming],
) -> std::io::Result<()> {
    writeln!(
        out,
        "seq,at_us,update_us,encode_us,image_us,worker_wait_us,submit_us,present_us,gpu_us,draw_calls,passes"
    )?;
    for (seq, s) in samples.iter().enumerate() {
        let Some(at) = s.at else { continue };
        write!(out, "{seq},{}", at.duration_since(start).as_micros())?;
        for value in [
            s.update_ms.map(|v| (v * 1000.).round() as u128),
            s.encode_ms.map(|v| (v * 1000.).round() as u128),
            s.image.map(|d| d.as_micros()),
            s.worker.map(|d| d.as_micros()),
            s.submit.map(|d| d.as_micros()),
            s.present.map(|d| d.as_micros()),
            s.gpu_us.map(u128::from),
            s.calls.map(u128::from),
            s.passes.map(u128::from),
        ] {
            write!(out, ",")?;
            if let Some(value) = value {
                write!(out, "{value}")?;
            }
        }
        writeln!(out)?;
    }
    out.flush()
}

#[test]
fn unavailable_timings_stay_blank_and_sequences_keep_their_gaps() {
    let start = Instant::now();
    let mut samples = [FrameTiming::default(); 2];
    samples[1] = FrameTiming {
        at: Some(start + std::time::Duration::from_micros(20)),
        update_ms: Some(1.25),
        image: Some(std::time::Duration::ZERO),
        gpu_us: Some(910),
        ..Default::default()
    };
    let mut csv = Vec::new();
    write_csv(&mut csv, start, &samples).unwrap();
    let csv = String::from_utf8(csv).unwrap();
    let mut lines = csv.lines();
    assert_eq!(lines.next().unwrap().split(',').count(), 11);
    assert_eq!(lines.next(), Some("1,20,1250,,0,,,,910,,"));
    assert!(lines.next().is_none());
}
