//! Bounded, per-resource nearest-neighbor detection. Fit only on older
//! samples so the three held-out observations cannot train away a change.
use super::{Diagnostic, Series};
use serde::Serialize;

#[derive(Serialize)]
pub struct Investigation {
    pub summary: String,
    pub findings: Vec<Finding>,
}

#[derive(Serialize)]
pub struct Finding {
    pub title: String,
    pub evidence: String,
    pub action: String,
    pub confidence: String,
}

struct Shift<'a> {
    series: &'a Series,
    baseline: f64,
    recent: f64,
    end: i64,
    diagnostic: &'a Diagnostic,
}

// Use distance to the third nearest neighbor. Isolated historical spikes
// should not turn a new, persistent excursion into familiar behavior.
fn distance(value: f64, baseline: &[(i64, f64)], exclude: Option<usize>) -> f64 {
    let mut distances: Vec<_> = baseline
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != exclude)
        .map(|(_, (_, x))| (x - value).abs())
        .collect();
    *distances.select_nth_unstable_by(2, f64::total_cmp).1
}

fn detect<'a>(diagnostic: &'a Diagnostic, series: &'a Series) -> Option<Shift<'a>> {
    let points = &series.points;
    if !(15..=24).contains(&points.len())
        || points.iter().any(|(_, v)| !v.is_finite())
        || points
            .windows(2)
            .any(|pair| pair[1].0.checked_sub(pair[0].0) != Some(300))
    {
        return None;
    }
    let (history, recent) = points.split_at(points.len() - 3);
    let mut scores: Vec<_> = history
        .iter()
        .enumerate()
        .map(|(i, (_, x))| distance(*x, history, Some(i)))
        .collect();
    scores.sort_by(f64::total_cmp);
    let mut values: Vec<_> = history.iter().map(|p| p.1).collect();
    values.sort_by(f64::total_cmp);
    let baseline = values[values.len() / 2];
    // Require a persistent excursion beyond 3x the empirical 90th percentile
    // of leave-one-out distances. Suppress tiny movements on flat baselines.
    let threshold = (3.0 * scores[(scores.len() * 9).div_ceil(10) - 1])
        .max(0.05 * baseline.abs())
        .max(f64::EPSILON);
    let rising = recent[0].1 > baseline;
    if recent
        .iter()
        .any(|(_, x)| (*x > baseline) != rising || distance(*x, history, None) <= threshold)
    {
        return None;
    }
    let mut held_out = [recent[0].1, recent[1].1, recent[2].1];
    held_out.sort_by(f64::total_cmp);
    Some(Shift {
        series,
        baseline,
        recent: held_out[1],
        end: recent[2].0,
        diagnostic,
    })
}

pub fn investigate(diagnostics: &[Diagnostic]) -> Option<Investigation> {
    let mut shifts: Vec<Shift<'_>> = Vec::new();
    let mut findings = Vec::new();
    for d in diagnostics.iter().take(6).filter(|d| d.status != "stale") {
        for series in d.metrics.iter().take(12) {
            if shifts.iter().any(|s| s.series.name == series.name) {
                continue;
            }
            if let Some(shift) = detect(d, series) {
                shifts.push(shift);
            }
        }
    }
    for shift in shifts.iter().take(6) {
        let peers: Vec<_> = shifts
            .iter()
            .filter(|s| s.end == shift.end && s.series.name != shift.series.name)
            .map(|s| s.series.name)
            .take(3)
            .collect();
        let direction = if shift.recent > shift.baseline {
            "up"
        } else {
            "down"
        };
        let mut evidence=format!("Median moved from {} to {} {}. All three recent five-minute samples were unusual against {} earlier samples.",
            shift.baseline,shift.recent,shift.series.unit,shift.series.points.len()-3);
        if !peers.is_empty() {
            evidence.push_str(&format!(
                " Also shifted in the same window: {}.",
                peers.join(", ")
            ));
        }
        findings.push(Finding {
            title: format!(
                "{} · {} shifted {}",
                shift.diagnostic.pillar, shift.series.name, direction
            ),
            evidence,
            action: shift.diagnostic.action.into(),
            confidence: "Short baseline".into(),
        });
    }
    let count = findings.len();
    for d in diagnostics.iter().take(6).filter(|d| d.status == "review") {
        if shifts.iter().take(6).any(|s| s.diagnostic.title == d.title) {
            continue;
        }
        findings.push(Finding {
            title: format!("{} · {}", d.pillar, d.title),
            evidence: d.evidence.clone(),
            action: d.action.into(),
            confidence: "Rule only".into(),
        });
    }
    if findings.is_empty() {
        return None;
    }
    let summary = if count == 0 {
        "Review the flagged checks. No persistent shift was established from available samples."
            .into()
    } else {
        format!("Showing {count} unusual metric changes detected locally with three nearest neighbors. Coincident changes do not establish a cause.")
    };
    Some(Investigation { summary, findings })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(name: &'static str, recent: f64) -> Series {
        Series {
            name,
            unit: "%",
            points: (0..18)
                .map(|i| (i * 300, if i < 15 { 20.0 } else { recent }))
                .collect(),
        }
    }

    fn diagnostic(metrics: Vec<Series>) -> Diagnostic {
        Diagnostic {
            pillar: "Performance efficiency",
            title: "Processor pressure",
            status: "pass",
            evidence: "Processor usage within target.".into(),
            action: "Check load against the query plan.",
            metrics,
        }
    }

    #[test]
    fn learns_each_baseline_and_links_only_distinct_aligned_shifts() {
        let mut delayed = series("Delayed", 80.0);
        for point in &mut delayed.points {
            point.0 -= 300;
        }
        let result = investigate(&[diagnostic(vec![
            series("Processor", 60.0),
            series("Processor", 60.0),
            series("Memory", 5.0),
            delayed,
            series("Stable", 20.0),
        ])])
        .unwrap();
        assert_eq!(result.findings.len(), 3);
        let cpu = result
            .findings
            .iter()
            .find(|f| f.title.contains("Processor"))
            .unwrap();
        assert!(cpu.evidence.contains("Memory"));
        assert!(!cpu.evidence.contains("Delayed"));
        assert!(cpu.evidence.contains("20"));
        assert!(cpu.evidence.contains("60"));
        assert!(cpu.action.contains("query plan"));
    }

    #[test]
    fn skips_stale_sparse_invalid_flat_and_transient_series() {
        let mut stale = diagnostic(vec![series("Stale", 90.0)]);
        stale.status = "stale";
        let mut missing = series("Gap", 90.0);
        missing.points.remove(16);
        let mut sparse = series("Sparse", 90.0);
        sparse.points.drain(..9);
        let mut spike = series("Spike", 20.0);
        spike.points[17].1 = 90.0;
        assert!(investigate(&[
            stale,
            diagnostic(vec![
                missing,
                sparse,
                spike,
                series("Invalid", f64::NAN),
                series("Flat", 20.0)
            ])
        ])
        .is_none());
    }

    #[test]
    fn recurring_values_in_a_multimodal_baseline_are_familiar() {
        let mut alternating = series("Processor", 90.0);
        for i in (0..15).step_by(2) {
            alternating.points[i].1 = 90.0;
        }
        assert!(investigate(&[diagnostic(vec![alternating])]).is_none());
    }

    #[test]
    fn reports_rule_evidence_without_claiming_anomaly_detection() {
        let mut d = diagnostic(vec![]);
        d.status = "review";
        d.evidence = "Efficiency target missed.".into();
        let result = investigate(&[d]).unwrap();
        assert_eq!(result.findings[0].evidence, "Efficiency target missed.");
        assert_eq!(result.findings[0].confidence, "Rule only");
    }
}
