//! Compact consecutive decisions while preserving open incidents across gaps.
use crate::{
    engine::{Decision, Evaluation, Policy},
    input::{Streams, minute, stamp},
};
use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct Report {
    pub(crate) policy: Policy,
    pub(crate) services: Vec<Service>,
}

#[derive(Serialize)]
pub(crate) struct Service {
    pub(crate) name: String,
    pub(crate) dual: Track,
    pub(crate) single: Track,
    pub(crate) last: Evaluation,
}

#[derive(Serialize, Default)]
pub(crate) struct Track {
    pub(crate) runs: Vec<Run>,
    pub(crate) pages: Vec<Page>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) labels: Vec<Label>,
}

#[derive(Serialize)]
pub(crate) struct Run {
    pub(crate) first: String,
    pub(crate) last: String,
    pub(crate) decision: Decision,
}

#[derive(Serialize)]
pub(crate) struct Page {
    pub(crate) opened: String,
    pub(crate) resolved: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct Label {
    pub(crate) event: &'static str,
    pub(crate) start: String,
    pub(crate) end: String,
    pub(crate) delay_minutes: Option<i64>,
}

impl Track {
    fn record(&mut self, first: i64, last: i64, decision: Decision) {
        if let Some(run) = self.runs.last_mut()
            && run.decision == decision
        {
            run.last = stamp(last);
            return;
        }
        let open = self.pages.last_mut().filter(|p| p.resolved.is_none());
        match (decision, open) {
            (Decision::Firing, None) => self.pages.push(Page {
                opened: stamp(first),
                resolved: None,
            }),
            (Decision::Quiet, Some(p)) => p.resolved = Some(stamp(first)),
            _ => {}
        }
        self.runs.push(Run {
            first: stamp(first),
            last: stamp(last),
            decision,
        });
    }

    fn annotate_demo(&mut self) {
        let base = minute("2026-01-01T00:00Z").unwrap();
        for (event, start, end) in [
            ("Brief spike", 360, 361),
            ("Outage", 480, 510),
            ("Sustained degradation", 720, 1080),
        ] {
            let delay_minutes = self
                .pages
                .iter()
                .map(|p| minute(&p.opened).unwrap() - base)
                .find(|&at| start < at && at <= end)
                .map(|at| at - start);
            self.labels.push(Label {
                event,
                start: stamp(base + start),
                end: stamp(base + end),
                delay_minutes,
            });
        }
    }
}

/// Evaluate observed ranges independently. A gap invalidates all histories,
/// but the existing tracks retain page state until a known quiet decision.
pub(crate) fn replay(streams: Streams, policy: Policy, demo: bool) -> Result<Report, &'static str> {
    let mut services = Vec::new();
    for (name, stream) in streams {
        let mut engine = policy.engine()?;
        let (mut dual, mut single) = (Track::default(), Track::default());
        let mut previous = None;
        let mut last = None;
        for (time, counts) in stream {
            if let Some(prev) = previous
                && time > prev + 1
            {
                engine = policy.engine()?;
                dual.record(prev + 1, time - 1, Decision::Unknown);
                single.record(prev + 1, time - 1, Decision::Unknown);
            }
            let evaluation = engine.push(counts);
            dual.record(time, time, evaluation.dual);
            single.record(time, time, evaluation.single);
            previous = Some(time);
            last = Some(evaluation);
        }
        if demo {
            dual.annotate_demo();
            single.annotate_demo();
        }
        services.push(Service {
            name,
            dual,
            single,
            last: last.expect("streams contain at least one observation"),
        });
    }
    Ok(Report { policy, services })
}
