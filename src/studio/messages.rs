// Core and MCP messages stay English; only their studio presentation is localized.

use zigzag::{i18n::tr, tr, trn};

fn leading_count(text: &str) -> Option<(u64, &str)> {
    let end = text.bytes().take_while(u8::is_ascii_digit).count();
    if end == 0 {
        return None;
    }
    let n = text[..end].parse().ok()?;
    Some((n, text[end..].strip_prefix(' ')?))
}

fn reason(why: &str) -> String {
    match why {
        "has more than one hole, so it can't be a single satin column" => {
            tr("has more than one hole, so it can't be a single satin column").into()
        }
        "branches or bends too much for an automatic satin; split it into simple strokes, or use Fill" => {
            tr("branches or bends too much for an automatic satin; split it into simple strokes, or use Fill").into()
        }
        _ => {
            if let Some(width) = why
                .strip_prefix("is ")
                .and_then(|s| s.strip_suffix(" mm wide in places; satin over ~10 mm snags. Use Fill"))
            {
                tr!(
                    "is {width} mm wide in places; satin over ~10 mm snags. Use Fill",
                    width = width
                )
            } else {
                why.to_owned()
            }
        }
    }
}

fn translate(message: &str) -> Option<String> {
    match message {
        "Design fits the hoop but isn't centered in it." => {
            return Some(tr("Design fits the hoop but isn't centered in it.").into());
        }
        "Completely covered by objects sewn on top; it won't be stitched." => {
            return Some(
                tr("Completely covered by objects sewn on top; it won't be stitched.").into(),
            );
        }
        "Looks like small lettering (under 4 mm tall). Fill won't read at this size: use Satin and keep letters at least 5 mm tall." =>
        {
            return Some(tr("Looks like small lettering (under 4 mm tall). Fill won't read at this size: use Satin and keep letters at least 5 mm tall.").into());
        }
        "Has a gap under 1 mm wide; thread will close it up." => {
            return Some(tr("Has a gap under 1 mm wide; thread will close it up.").into());
        }
        "The motif has no lines, or no size." => {
            return Some(tr("The motif has no lines, or no size.").into());
        }
        "A motif fill with no motif is filled instead: draw one and use Use as Motif." => {
            return Some(
                tr("A motif fill with no motif is filled instead: draw one and use Use as Motif.")
                    .into(),
            );
        }
        _ => {}
    }

    if let Some(rest) = message.strip_prefix("The thread crosses ") {
        let (rows, _) = leading_count(rest)?;
        return Some(tr!(
            "The thread crosses {rows} rows of stitches already sewn on its way from one part of this object to the next, and shows on top of them.",
            rows = rows
        ));
    }

    if let Some(rest) = message.strip_prefix("Design is ") {
        let (width, rest) = rest.split_once(" × ")?;
        let (height, rest) = rest.split_once(" mm; the hoop sews ")?;
        let (hoop_width, hoop_height) = rest.split_once(" × ")?;
        let hoop_height = hoop_height.strip_suffix(" mm.")?;
        return Some(tr!(
            "Design is {width} × {height} mm; the hoop sews {hoop_width} × {hoop_height} mm.",
            width = width,
            height = height,
            hoop_width = hoop_width,
            hoop_height = hoop_height
        ));
    }

    if let Some(width) = message
        .strip_prefix("Only ")
        .and_then(|s| s.strip_suffix(" mm across: too small to fill. Make it bigger or use Run."))
    {
        return Some(tr!(
            "Only {width} mm across: too small to fill. Make it bigger or use Run.",
            width = width
        ));
    }

    if let Some(width) = message
        .strip_prefix("Only ")
        .and_then(|s| s.strip_suffix(" mm wide: Satin looks cleaner than Fill on narrow shapes."))
    {
        return Some(tr!(
            "Only {width} mm wide: Satin looks cleaner than Fill on narrow shapes.",
            width = width
        ));
    }

    if let Some(rest) = message.strip_prefix("Satin up to ") {
        let (max, rest) = rest.split_once(" mm wide: stitches longer than ")?;
        let (split, _) = rest.split_once(" mm are split so they don't snag.")?;
        return Some(tr!(
            "Satin up to {max} mm wide: stitches longer than {split} mm are split so they don't snag.",
            max = max,
            split = split
        ));
    }

    if let Some(max) = message.strip_prefix("Satin up to ").and_then(|s| {
        s.strip_suffix(
            " mm wide: stitches over ~7 mm get loose and snag. Turn on auto split or use Fill.",
        )
    }) {
        return Some(tr!(
            "Satin up to {max} mm wide: stitches over ~7 mm get loose and snag. Turn on auto split or use Fill.",
            max = max
        ));
    }

    if let Some(mean) = message
        .strip_prefix("Satin only ")
        .and_then(|s| s.strip_suffix(" mm wide on average: too narrow to look smooth. Use Run."))
    {
        return Some(tr!(
            "Satin only {mean} mm wide on average: too narrow to look smooth. Use Run.",
            mean = mean
        ));
    }

    if let Some(rest) = message.strip_suffix(
        " mm wide (thin strokes and points): it sews thin and ragged there. Make the letters taller, or pick a font with heavier strokes.",
    ) {
        let (percent, narrow) = rest.split_once("% of this satin is under ")?;
        return Some(tr!(
            "{percent}% of this satin is under {narrow} mm wide (thin strokes and points): it sews thin and ragged there. Make the letters taller, or pick a font with heavier strokes.",
            percent = percent,
            narrow = narrow
        ));
    }

    if let Some(rest) = message.strip_suffix(
        " mm wide (thin strokes and points): it sews thin and ragged there. Make it larger, or sew its thin parts as Run objects of their own.",
    ) {
        let (percent, narrow) = rest.split_once("% of this satin is under ")?;
        return Some(tr!(
            "{percent}% of this satin is under {narrow} mm wide (thin strokes and points): it sews thin and ragged there. Make it larger, or sew its thin parts as Run objects of their own.",
            percent = percent,
            narrow = narrow
        ));
    }

    if let Some(rest) = message.strip_prefix("Part of this shape ") {
        let why = rest.strip_suffix("; it's filled instead.")?;
        return Some(tr!(
            "Part of this shape {why}; it's filled instead.",
            why = reason(why)
        ));
    }

    if let Some(rest) = message.strip_prefix("Couldn't work out this object's stitches (") {
        let what = rest.strip_suffix(
            "); it's left out. Try another stitch type, Object › Path › Clean Up, or Simplify.",
        )?;
        let what = if what == "unknown error" {
            tr("unknown error")
        } else {
            what
        };
        return Some(tr!(
            "Couldn't work out this object's stitches ({what}); it's left out. Try another stitch type, Object › Path › Clean Up, or Simplify.",
            what = what
        ));
    }

    if let Some(rest) = message.strip_prefix("The tile is ") {
        let (width, rest) = rest.split_once(" × ")?;
        let (height, _) =
            rest.split_once(" mm: under 1.5 mm, the motif is lost in the stitches.")?;
        return Some(tr!(
            "The tile is {width} × {height} mm: under 1.5 mm, the motif is lost in the stitches.",
            width = width,
            height = height
        ));
    }

    if let Some(rest) = message.strip_prefix("The motif ends ") {
        let (gap, _) = rest.split_once(
            " mm from where the next copy starts (its start, one tile to the right): a straight stitch joins them.",
        )?;
        return Some(tr!(
            "The motif ends {gap} mm from where the next copy starts (its start, one tile to the right): a straight stitch joins them.",
            gap = gap
        ));
    }

    if let Some(rest) = message.strip_suffix(
        "% of the motif runs along the fill's rows, and won't show: turn the fill's angle, or the motif.",
    ) {
        return Some(tr!(
            "{percent}% of the motif runs along the fill's rows, and won't show: turn the fill's angle, or the motif.",
            percent = rest
        ));
    }

    if let Some(rest) = message.strip_prefix("Thread piles up over ") {
        let (area, rest) = rest.split_once(" mm² (")?;
        let (thread, at) = rest.split_once(" mm of it in one square millimetre at ")?;
        let at = at.strip_suffix("; a single layer of satin is about 5): stitching that thick is stiff and breaks needles. Open the spacing, or keep objects from lying on top of each other there.")?;
        return Some(tr!(
            "Thread piles up over {area} mm² ({thread} mm of it in one square millimetre at {at}; a single layer of satin is about 5): stitching that thick is stiff and breaks needles. Open the spacing, or keep objects from lying on top of each other there.",
            area = area,
            thread = thread,
            at = at
        ));
    }

    let (n, rest) = leading_count(message)?;
    if let Some(rest) = rest
        .strip_prefix("stitch shorter than the shortest the document allows (")
        .or_else(|| rest.strip_prefix("stitches shorter than the shortest the document allows ("))
    {
        let (minimum, rest) = rest.split_once(" mm; the shortest is ")?;
        let (shortest, rest) = rest.split_once(" mm, at ")?;
        let (at, _) = rest.split_once("): a machine that drops short stitches would drop ")?;
        return Some(trn!(
            "{n} stitch shorter than the shortest the document allows ({minimum} mm; the shortest is {shortest} mm, at {at}): a machine that drops short stitches would drop it.",
            "{n} stitches shorter than the shortest the document allows ({minimum} mm; the shortest is {shortest} mm, at {at}): a machine that drops short stitches would drop them.",
            n = n,
            minimum = minimum,
            shortest = shortest,
            at = at
        ));
    }

    if let Some(rest) = rest
        .strip_prefix("stitch longer than ")
        .or_else(|| rest.strip_prefix("stitches longer than "))
    {
        let (limit, rest) = rest.split_once(" mm (the longest is ")?;
        let (longest, rest) = rest.split_once(" mm, at ")?;
        let (at, _) = rest.split_once("): more than a machine sews as one stitch.")?;
        return Some(trn!(
            "{n} stitch longer than {limit} mm (the longest is {longest} mm, at {at}): more than a machine sews as one stitch. Shorten the stitch length, or turn on a satin's auto split.",
            "{n} stitches longer than {limit} mm (the longest is {longest} mm, at {at}): more than a machine sews as one stitch. Shorten the stitch length, or turn on a satin's auto split.",
            n = n,
            limit = limit,
            longest = longest,
            at = at
        ));
    }

    if let Some(rest) = rest
        .strip_prefix("piece of thread between cuts with under ")
        .or_else(|| rest.strip_prefix("pieces of thread between cuts with under "))
    {
        let (stitches, rest) = rest.split_once(" stitches or ")?;
        let (length, rest) = rest.split_once(" mm of sewing (the shortest is ")?;
        let (shortest, rest) = rest.split_once(" mm, at ")?;
        let (at, _) = rest.split_once("): a trimmer can miss a piece that short.")?;
        return Some(trn!(
            "{n} piece of thread between cuts with under {stitches} stitches or {length} mm of sewing (the shortest is {shortest} mm, at {at}): a trimmer can miss a piece that short. Join it to what's beside it (Connect, in the Document panel) or make it longer.",
            "{n} pieces of thread between cuts with under {stitches} stitches or {length} mm of sewing (the shortest is {shortest} mm, at {at}): a trimmer can miss a piece that short. Join it to what's beside it (Connect, in the Document panel) or make it longer.",
            n = n,
            stitches = stitches,
            length = length,
            shortest = shortest,
            at = at
        ));
    }

    if let Some(rest) = rest
        .strip_prefix("spot where ")
        .or_else(|| rest.strip_prefix("spots where "))
    {
        let (points, rest) = rest.split_once(" or more needle points fall within ")?;
        let (distance, rest) = rest.split_once(" mm of each other (up to ")?;
        let (most, rest) = rest.split_once(", at ")?;
        let (at, _) = rest
            .split_once("): that many holes in one place can cut the cloth or break the thread.")?;
        return Some(trn!(
            "{n} spot where {points} or more needle points fall within {distance} mm of each other (up to {most}, at {at}): that many holes in one place can cut the cloth or break the thread. Short stitches (on a satin's tight curves) and a wider tip spread them.",
            "{n} spots where {points} or more needle points fall within {distance} mm of each other (up to {most}, at {at}): that many holes in one place can cut the cloth or break the thread. Short stitches (on a satin's tight curves) and a wider tip spread them.",
            n = n,
            points = points,
            distance = distance,
            most = most,
            at = at
        ));
    }

    None
}

pub fn issue(message: &str) -> String {
    translate(message).unwrap_or_else(|| message.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_issue_text_is_unchanged() {
        zigzag::i18n::set_thread_language(Some("en"));
        for message in [
            "Design is 120.0 × 90.0 mm; the hoop sews 100 × 100 mm.",
            "1 stitch shorter than the shortest the document allows (0.4 mm; the shortest is 0.1 mm, at 1.0, 2.0 mm): a machine that drops short stitches would drop it.",
            "2 pieces of thread between cuts with under 4 stitches or 2 mm of sewing (the shortest is 1.0 mm, at 1.0, 2.0 mm): a trimmer can miss a piece that short. Join it to what's beside it (Connect, in the Document panel) or make it longer.",
            "Part of this shape is 12.0 mm wide in places; satin over ~10 mm snags. Use Fill; it's filled instead.",
        ] {
            assert_eq!(issue(message), message);
        }
    }

    #[test]
    fn chinese_issue_text_keeps_values() {
        zigzag::i18n::set_thread_language(Some("zh_Hans"));
        let text = issue("Design is 120.0 × 90.0 mm; the hoop sews 100 × 100 mm.");
        assert!(
            text.contains("120.0 × 90.0") && text.contains("100 × 100"),
            "{text}"
        );
        let text = issue(
            "2 pieces of thread between cuts with under 4 stitches or 2 mm of sewing (the shortest is 1.0 mm, at 1.0, 2.0 mm): a trimmer can miss a piece that short. Join it to what's beside it (Connect, in the Document panel) or make it longer.",
        );
        assert!(text.contains("2") && text.contains("1.0, 2.0 mm"), "{text}");
        assert_eq!(
            issue("a message from the future"),
            "a message from the future"
        );
        zigzag::i18n::set_thread_language(Some("en"));
    }
}
