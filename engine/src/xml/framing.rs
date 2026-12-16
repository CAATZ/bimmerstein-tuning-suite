//! Linear XML sections, following DefinitionLibrary._linear_framings in Beta 18.
use super::{Definition, Field, Storage};
use std::{cmp::Reverse, collections::HashMap};

#[derive(Debug, Clone, Copy)]
pub(super) struct Embedded {
    pub image_size: usize,
    offset: usize,
}

impl Embedded {
    pub fn translate(self, field: &mut Field) {
        if field.storage.width() == 0 {
            return;
        }
        // The definition was validated against the partial size, and the
        // entire partial fits in this image at the inferred offset.
        field.address += self.offset;
        if let Storage::Mapped { offsets, .. } = &mut field.storage {
            for byte in offsets {
                *byte += self.offset;
            }
        }
    }
}

fn addresses(def: &Definition) -> impl Iterator<Item = (&str, usize)> {
    def.tables
        .iter()
        .map(|t| &t.values)
        .filter(|f| !matches!(f.storage, Storage::Bit(_)))
        .map(|f| (f.name.as_str(), f.address))
        .chain(
            def.bit_tables
                .values()
                .map(|f| (f.name.as_str(), f.address)),
        )
}

/// Pool same-name table deltas across sibling IDs in this document only.
/// A sparse pair may use another pair's evidence with the same size and
/// memory models. No ID position or family-specific offset is assumed.
fn infer(defs: &[Definition], active: &Definition) -> Option<(usize, Embedded)> {
    let image_size = active.size?;
    let id = active.internal_id.as_deref()?;
    let paired = |d: &Definition| {
        d.id.eq_ignore_ascii_case(&active.id)
            && d.internal_id.as_deref() == Some(id)
            && d.size.is_some_and(|n| n < image_size)
    };
    if !defs.iter().any(paired) {
        return None;
    }

    let mut variants = HashMap::<_, Vec<_>>::new();
    for d in defs {
        if let (Some(size), Some(id)) = (d.size, d.internal_id.as_deref()) {
            variants
                .entry((d.id.to_ascii_lowercase(), id))
                .or_default()
                .push((size, d));
        }
    }
    let active_frame = (image_size, active.memory_model.as_deref());
    let mut evidence = HashMap::<_, HashMap<usize, usize>>::new();
    for group in variants.values().filter(|g| g.len() > 1) {
        for &(full_size, full) in group {
            let full_frame = (full_size, full.memory_model.as_deref());
            let concrete: HashMap<_, _> = addresses(full).collect();
            for &(size, partial) in group {
                let frame = (size, partial.memory_model.as_deref());
                if size >= full_size || (frame != active_frame && full_frame != active_frame) {
                    continue;
                }
                let counts = evidence.entry((frame, full_frame)).or_default();
                for (name, start) in addresses(partial) {
                    if let Some(delta) = concrete.get(name).and_then(|at| at.checked_sub(start))
                        && delta > 0
                        && delta <= full_size - size
                    {
                        *counts.entry(delta).or_default() += 1;
                    }
                }
            }
        }
    }
    // Python requires three supporting tables and at least 80% agreement.
    let (_, size, _, offset, model) = evidence
        .into_iter()
        .filter_map(|(((size, model), (full, _)), counts)| {
            let total: usize = counts.values().sum();
            let (offset, votes) = counts.into_iter().max_by_key(|&(_, n)| n)?;
            (votes >= 3 && votes * 5 >= total * 4).then_some((
                Reverse(votes),
                size,
                full,
                offset,
                model,
            ))
        })
        .min()?;
    let index = defs
        .iter()
        .position(|d| paired(d) && d.size == Some(size) && d.memory_model.as_deref() == model)?;
    Some((index, Embedded { image_size, offset }))
}

pub(super) fn take_sections(defs: &mut Vec<Definition>, index: usize) -> Vec<Definition> {
    let inferred = infer(defs, &defs[index]);
    let full = defs.remove(index);
    let Some((other, frame)) = inferred else {
        return vec![full];
    };
    let mut partial = defs.swap_remove(other - usize::from(index < other));
    // The full definition owns the image identity on open and reload. The
    // partial's own probe position need not mirror the full ID's position.
    partial.probe = full.probe.clone();
    partial.embedded = Some(frame);
    vec![partial, full]
}
