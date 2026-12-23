//! Script-free timeline with textual equivalents for every interval.
use crate::{
    input::minute,
    report::{Report, Track},
};
use std::io::{self, Write};

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn track(out: &mut impl Write, title: &str, t: &Track) -> io::Result<()> {
    write!(
        out,
        "<section><h3>{title} · {} pages</h3><div class=bar aria-hidden=true>",
        t.pages.len()
    )?;
    for r in &t.runs {
        let n = minute(&r.last).unwrap() - minute(&r.first).unwrap() + 1;
        write!(out, "<span class={:?} style='flex:{n}'></span>", r.decision)?;
    }
    write!(
        out,
        "</div><table><thead><tr><th>Page</th><th>Opened</th><th>Resolved</th></tr></thead><tbody>"
    )?;
    for (i, p) in t.pages.iter().enumerate() {
        write!(
            out,
            "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
            i + 1,
            p.opened,
            p.resolved.as_deref().unwrap_or("Still open")
        )?;
    }
    write!(out, "</tbody></table>")?;
    if !t.labels.is_empty() {
        write!(
            out,
            "<table><thead><tr><th>Event</th><th>Start → end</th><th>First page delay</th></tr></thead><tbody>"
        )?;
        for l in &t.labels {
            let delay = l
                .delay_minutes
                .map_or_else(|| "No page".into(), |d| format!("{d} min"));
            write!(
                out,
                "<tr><td>{}</td><td>{} → {}</td><td>{delay}</td></tr>",
                l.event, l.start, l.end
            )?;
        }
        write!(out, "</tbody></table>")?;
    }
    write!(
        out,
        "<details><summary>All decisions by bucket end</summary><table><thead><tr><th>Decision</th><th>First</th><th>Last</th></tr></thead><tbody>"
    )?;
    for r in &t.runs {
        write!(
            out,
            "<tr><td>{:?}</td><td>{}</td><td>{}</td></tr>",
            r.decision, r.first, r.last
        )?;
    }
    writeln!(out, "</tbody></table></details></section>")
}

/// Only validated timestamps and static labels bypass text escaping.
pub(crate) fn render(out: &mut impl Write, report: &Report) -> io::Result<()> {
    write!(out, "{}", include_str!("header.html"))?;
    write!(
        out,
        "<details><summary>Policy settings</summary><pre>{}</pre></details>",
        escape(&serde_json::to_string_pretty(&report.policy)?)
    )?;
    for service in &report.services {
        let runs = &service.dual.runs;
        write!(
            out,
            "<h2>{}</h2><p>{} → {} · UTC bucket ends</p>",
            escape(&service.name),
            runs.first().unwrap().first,
            runs.last().unwrap().last
        )?;
        track(out, "Dual window", &service.dual)?;
        track(out, "Fast long window only", &service.single)?;
    }
    write!(out, "</main></body></html>")
}
