//! Read-only comparison of paired readings in acquisition order.
use crate::logger::Sample;
use serde::Serialize;

#[derive(Debug, Serialize, Default)]
pub struct Report {
    pub total: usize,
    pub paired: usize,
    pub points: Vec<(f64, f64)>,
    pub mean_afr_error: Option<f64>,
    pub mean_absolute_error: Option<f64>,
    pub mean_target: Option<f64>,
    pub mean_actual: Option<f64>,
    /// Wideband minus target, cut at -0.5, -0.2, +0.2 and +0.5 AFR.
    pub distribution: [usize; 5],
}

pub fn compare<'a>(
    samples: impl IntoIterator<Item = &'a Sample>,
    actual: &str,
    target: &str,
) -> Result<Report, String> {
    if actual.is_empty() || target.is_empty() || actual == target {
        return Err("Choose distinct wideband and target channels.".into());
    }
    let mut report = Report::default();
    let (mut sum, mut absolute, mut targets, mut readings) = (0., 0., 0., 0.);
    for sample in samples {
        report.total += 1;
        if let (Some(&x), Some(&y)) = (sample.values.get(target), sample.values.get(actual)) {
            let diff = y - x;
            sum += diff;
            absolute += diff.abs();
            targets += x;
            readings += y;
            if !sum.is_finite()
                || !absolute.is_finite()
                || !targets.is_finite()
                || !readings.is_finite()
            {
                return Err("Check the selected AFR readings.".into());
            }
            // Decimal readings can subtract to just below a boundary (14.7 - 14.5).
            // Allow roundoff in the inputs for binning only. Keep the actual error
            // for the statistics and cap the allowance for out-of-range CSV inputs.
            let tolerance = (f64::EPSILON * x.abs().max(y.abs())).min(1e-12);
            let bin = [-0.5, -0.2, 0.2, 0.5].partition_point(|v| diff >= *v - tolerance);
            report.distribution[bin] += 1;
            report.points.push((x, y));
        }
    }
    report.paired = report.points.len();
    if report.paired > 0 {
        let n = report.paired as f64;
        report.mean_afr_error = Some(sum / n);
        report.mean_absolute_error = Some(absolute / n);
        report.mean_target = Some(targets / n);
        report.mean_actual = Some(readings / n);
    }
    Ok(report)
}
