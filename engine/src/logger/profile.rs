use super::{Channel, csv_log};
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub units: String,
    pub livedata: bool,
    pub graph: bool,
    pub dash: bool,
}

impl Entry {
    pub fn selected(c: &Channel) -> Self {
        Self {
            id: c.id.clone(),
            units: c.conversion().units.clone(),
            livedata: true,
            graph: true,
            dash: true,
        }
    }
}

pub fn parse(xml: &str) -> Result<(Vec<Entry>, Option<PathBuf>), String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if !root.has_tag_name("profile") || root.attribute("protocol").is_some_and(|s| s != "DS2") {
        return Err("Choose a DS2 logger profile XML file.".into());
    }
    let directory = root
        .children()
        .find(|tag| tag.has_tag_name("logfilelocation"))
        .and_then(|tag| tag.attribute("dir"))
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute());
    let mut entries = Vec::new();
    for tag in ["parameters", "switches", "externals"] {
        for item in root
            .children()
            .filter(|n| n.has_tag_name(tag))
            .flat_map(|n| n.children())
            .filter(|n| n.is_element())
        {
            let selected = |flag| item.attribute(flag) == Some("selected");
            entries.push(Entry {
                id: item.attribute("id").unwrap_or_default().into(),
                units: item.attribute("units").unwrap_or_default().into(),
                livedata: selected("livedata"),
                graph: selected("graph"),
                dash: selected("dash"),
            });
        }
    }
    Ok((entries, directory))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Save only the static shapes emitted by the logger graph, never active SVG.
pub fn save_plot(dir: &Path, svg: &str) -> Result<PathBuf, String> {
    let doc = roxmltree::Document::parse(svg).map_err(|e| e.to_string())?;
    if !doc.root_element().has_tag_name("svg") {
        return Err("Expected a graph SVG.".into());
    }
    for node in doc.descendants() {
        if node.is_pi() {
            return Err("Unsupported graph instruction.".into());
        }
        if !node.is_element() {
            continue;
        }
        if !matches!(
            node.tag_name().name(),
            "svg" | "line" | "path" | "rect" | "text"
        ) || node
            .tag_name()
            .namespace()
            .is_some_and(|ns| ns != "http://www.w3.org/2000/svg")
        {
            return Err("Unsupported graph element.".into());
        }
        for attr in node.attributes() {
            let safe = match attr.name() {
                "width" | "height" | "viewBox" | "font-family" | "font-size" | "x" | "y" | "x1"
                | "x2" | "y1" | "y2" | "d" | "stroke-width" | "text-anchor" => true,
                "stroke-dasharray" => matches!(attr.value(), "4 3" | "7 4"),
                "opacity" => attr
                    .value()
                    .parse::<f64>()
                    .is_ok_and(|v| (0.0..=1.0).contains(&v)),
                "fill" | "stroke" => {
                    attr.value() == "none"
                        || attr.value().strip_prefix('#').is_some_and(|v| {
                            v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit())
                        })
                }
                _ => false,
            };
            if !safe || attr.namespace().is_some() {
                return Err(format!("Unsupported graph attribute {}", attr.name()));
            }
        }
    }
    write_graph(dir, "svg", svg.as_bytes())
}

pub fn save_plot_data(dir: &Path, data: &[u8]) -> Result<PathBuf, String> {
    let extension = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if data.starts_with(b"time (s),") {
        "csv"
    } else {
        return Err("Expected graph CSV or PNG.".into());
    };
    write_graph(dir, extension, data)
}

fn write_graph(dir: &Path, extension: &str, data: &[u8]) -> Result<PathBuf, String> {
    let (path, mut file) = csv_log::new_file(dir, "graph", extension)?;
    file.write_all(data).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn save(
    dir: &Path,
    entries: &[Entry],
    channels: &[Channel],
    indices: &[usize],
    log_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    let mut xml = String::from("<profile protocol=\"DS2\">");
    if let Some(directory) = log_dir {
        xml.push_str(&format!(
            "<logfilelocation dir=\"{}\"/>",
            escape(&directory.to_string_lossy())
        ));
    }
    for (is_switch, container, tag) in [
        (false, "parameters", "parameter"),
        (true, "switches", "switch"),
    ] {
        xml.push_str(&format!("<{container}>"));
        for (e, &i) in entries.iter().zip(indices) {
            if channels[i].discrete() != is_switch {
                continue;
            }
            xml.push_str(&format!(
                "<{tag} id=\"{}\" units=\"{}\"",
                escape(&e.id),
                escape(&e.units)
            ));
            for (flag, on) in [
                ("livedata", e.livedata),
                ("graph", e.graph),
                ("dash", e.dash),
            ] {
                if on {
                    xml.push_str(&format!(" {flag}=\"selected\""))
                }
            }
            xml.push_str("/>");
        }
        xml.push_str(&format!("</{container}>"));
    }
    xml.push_str("</profile>");
    roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
    let (path, mut file) = csv_log::new_file(dir, "profile", "xml")?;
    file.write_all(xml.as_bytes()).map_err(|e| e.to_string())?;
    Ok(path)
}
