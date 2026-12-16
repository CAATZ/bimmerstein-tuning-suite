//! Shared CLI and editor representation of a complete calibrated table.
use crate::{
    Document, Kind, Storage,
    Target::{self, Cell, X, Y},
};

fn numeric(storage: &Storage) -> bool {
    !matches!(storage, Storage::Index | Storage::Labels(_))
}

impl Document {
    /// Copy a complete table without losing precision on paste.
    pub fn table_text(&self) -> Result<String, String> {
        self.format_table(true)
    }

    /// Match the definition's display precision for CLI reads, including axes.
    pub fn displayed_table_text(&self) -> Result<String, String> {
        self.format_table(false)
    }

    fn format_table(&self, preserve_precision: bool) -> Result<String, String> {
        let t = self.table();
        let text = |target| {
            self.read(target).map(|reading| {
                // Preserve formatting, hex and presets. Expand decimal numbers
                // when the displayed precision would drop calibrated information.
                if preserve_precision
                    && reading.text.parse::<f64>().is_ok_and(|n| n != reading.real)
                    && t.presets(target).is_none()
                {
                    reading.real.to_string()
                } else {
                    reading.text
                }
            })
        };
        let mut rows = Vec::new();
        let dimension = match t.kind {
            Kind::Map => 3,
            Kind::Curve => 2,
            _ => 1,
        };
        rows.push(format!("[Table{dimension}D]"));
        if dimension > 1 && numeric(&t.x.storage) {
            let axis = (0..t.cols)
                .map(|i| text(X(i)))
                .collect::<Result<Vec<_>, _>>()?;
            rows.push(if dimension == 3 {
                format!("\t{}", axis.join("\t"))
            } else {
                axis.join("\t")
            });
        } else if dimension == 2 && numeric(&t.y.storage) {
            let axis = (0..t.rows)
                .map(|i| text(Y(i)))
                .collect::<Result<Vec<_>, _>>()?;
            rows.push(axis.join("\t"));
        }
        let mut cells = Vec::new();
        for r in 0..t.rows {
            if dimension == 3 && numeric(&t.y.storage) {
                cells.push(text(Y(r))?);
            }
            for c in 0..t.cols {
                cells.push(text(Cell(r, c))?);
            }
            if dimension == 3 || r + 1 == t.rows {
                rows.push(cells.join("\t"));
                cells.clear();
            }
        }

        Ok(rows.join("\n"))
    }

    // A whole-table paste always uses the defined scale, even in a raw view.
    pub(super) fn paste_table(
        &mut self,
        anchor: usize,
        body: &str,
    ) -> Result<crate::EditReport, String> {
        let t = self.table();
        let mut changes = Vec::new();
        let mut report = crate::EditReport::default();
        let mut put = |at: Target, value: &str| -> Result<(), String> {
            if matches!(value.trim(), "" | "x") {
                report.skipped += 1;
                return Ok(());
            }
            let (field, _) = t.locate(at)?;
            if matches!(field.storage, Storage::Fixed(_))
                && value.trim().parse::<f64>() == Ok(self.read(at)?.real)
            {
                report.skipped += 1;
                return Ok(());
            }
            report += self.append_change(&mut changes, at, value, false, false)?;
            Ok(())
        };
        let x = numeric(&t.x.storage);
        let y = numeric(&t.y.storage);
        let mut lines = body.lines();
        if (x || y) && lines.clone().nth(1).is_some() && matches!(t.kind, Kind::Map | Kind::Curve) {
            let map = t.kind == Kind::Map;
            if x || !map {
                let line = lines.next().unwrap();
                let line = if map {
                    line.strip_prefix('\t').unwrap_or(line)
                } else {
                    line
                };
                for (i, token) in (0..if x { t.cols } else { t.rows }).zip(line.split('\t')) {
                    put(if x { X(i) } else { Y(i) }, token)?;
                }
            }
            if map {
                for (r, line) in (0..t.rows).zip(lines) {
                    let mut fields = line.split('\t');
                    if y {
                        put(Y(r), fields.next().unwrap_or_default())?;
                    }
                    for (c, token) in (0..t.cols).zip(fields) {
                        put(Cell(r, c), token)?;
                    }
                }
            } else {
                for (i, token) in (0..t.rows * t.cols).zip(lines.next().unwrap().split('\t')) {
                    put(Cell(i / t.cols, i % t.cols), token)?;
                }
            }
        } else {
            for (i, token) in (anchor..t.rows * t.cols).zip(lines.flat_map(|s| s.split('\t'))) {
                put(Cell(i / t.cols, i % t.cols), token)?;
            }
        }
        self.apply_named(Self::merge_changes(changes)?, "Paste table")?;
        Ok(report)
    }
}
