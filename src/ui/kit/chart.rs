//! Daily step bar chart: pure geometry plus drawing. Axis labels stay inside the area.
use super::{
    layout::Rect,
    render::{Align, Painter},
    theme::{Color, TextStyle, Theme},
};

pub const AXIS_WIDTH: f32 = 48.0;
pub const LABEL_HEIGHT: f32 = 22.0;
const TOP_PAD: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Normal,
    Partial,
    Empty,
}
#[derive(Clone, Debug)]
pub struct Bar {
    pub steps: f32,
    pub goal: Option<f32>,
    pub style: Style,
    pub label: String,
}
/// Bars are drawn inside this rectangle.
pub fn plot(area: Rect) -> Rect {
    Rect::new(
        area.x + AXIS_WIDTH,
        area.y + TOP_PAD,
        (area.w - AXIS_WIDTH).max(0.0),
        (area.h - TOP_PAD - LABEL_HEIGHT).max(0.0),
    )
}
/// Full-height columns, one per bar, used for drawing and hit testing.
pub fn slots(area: Rect, n: usize) -> Vec<Rect> {
    let plot = plot(area);
    let w = plot.w / n.max(1) as f32;
    (0..n)
        .map(|i| Rect::new(plot.x + i as f32 * w, plot.y, w, plot.h))
        .collect()
}
fn label_width(text: &str) -> f32 {
    text.chars().count() as f32 * 7.0 + 4.0
}
/// Labels to draw, newest first: every n-th bar counted back from the last, centred under
/// its bar but clamped into the plot so the final label is never clipped, and dropped
/// when it would touch a label already placed.
pub fn label_layout(area: Rect, labels: &[String]) -> Vec<(usize, Rect)> {
    let n = labels.len();
    let plot = plot(area);
    let slot = plot.w / n.max(1) as f32;
    let widest = labels.iter().map(|l| label_width(l)).fold(0.0, f32::max);
    let every = ((widest + 6.0) / slot.max(1.0)).ceil().max(1.0) as usize;
    let mut placed: Vec<(usize, Rect)> = Vec::new();
    for i in (0..n).rev() {
        if !(n - 1 - i).is_multiple_of(every) {
            continue;
        }
        let w = label_width(&labels[i]);
        let x = (plot.x + (i as f32 + 0.5) * slot - w / 2.0)
            .min(plot.right() - w)
            .max(plot.x);
        let rect = Rect::new(x, plot.bottom() + 4.0, w, LABEL_HEIGHT - 6.0);
        if placed
            .iter()
            .all(|(_, r)| rect.right() + 4.0 <= r.x || r.right() + 4.0 <= rect.x)
        {
            placed.push((i, rect));
        }
    }
    placed
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    /// Today's target: solid.
    Current,
    /// The highest day in the range: dotted.
    Highest,
    /// A target that applied to an earlier day in the range: dotted.
    Past,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub value: f32,
    pub kind: LineKind,
}
/// Full-width reference lines in label priority order: today's target, the highest day,
/// then earlier targets newest first. A value shared with a target keeps the target's line.
pub fn lines(bars: &[Bar]) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut push = |value: f32, kind| {
        if value > 0.0 && out.iter().all(|l| l.value.round() != value.round()) {
            out.push(Line { value, kind });
        }
    };
    if let Some(goal) = bars.last().and_then(|b| b.goal) {
        push(goal, LineKind::Current);
    }
    let goals: Vec<f32> = bars.iter().rev().filter_map(|b| b.goal).collect();
    let highest = bars.iter().map(|b| b.steps).fold(0.0, f32::max);
    // A highest day equal to an earlier target shares that target's dotted line.
    if !goals.iter().any(|g| g.round() == highest.round()) {
        push(highest, LineKind::Highest);
    }
    for goal in goals {
        push(goal, LineKind::Past);
    }
    out
}
/// Axis labels as (value, centre y), placed in priority order: today's target, the top
/// line, zero, then the rest. A label that would overlap one already placed is left off,
/// and so is its dotted line.
pub fn axis_labels(plot: Rect, lines: &[Line], max: f32) -> Vec<(f32, f32)> {
    const SPACING: f32 = 14.0;
    let y = |v: f32| plot.bottom() - plot.h * v / max;
    let mut values: Vec<f32> = Vec::new();
    values.extend(
        lines
            .iter()
            .filter(|l| l.kind == LineKind::Current)
            .map(|l| l.value),
    );
    if let Some(top) = lines.iter().map(|l| l.value).reduce(f32::max)
        && !values.contains(&top)
    {
        values.push(top);
    }
    values.push(0.0);
    for line in lines {
        if !values.contains(&line.value) {
            values.push(line.value);
        }
    }
    let mut placed: Vec<(f32, f32)> = Vec::new();
    for v in values {
        let at = y(v);
        if placed.iter().all(|(_, p)| (p - at).abs() >= SPACING) {
            placed.push((v, at));
        }
    }
    placed
}
fn dotted(p: &Painter, from: f32, to: f32, y: f32, c: Color) {
    let mut x = from;
    while x < to {
        p.fill_rect(Rect::new(x, y - 0.5, 2.0f32.min(to - x), 1.0), c);
        x += 5.0;
    }
}
pub fn axis_max(bars: &[Bar]) -> f32 {
    bars.iter()
        .map(|b| b.steps.max(b.goal.unwrap_or(0.0)))
        .fold(1.0, f32::max)
}
pub fn bar_rect(slot: Rect, steps: f32, max: f32) -> Rect {
    let gap = if slot.w > 8.0 { 3.0 } else { 1.0 };
    let h = (slot.h * steps / max).clamp(0.0, slot.h);
    Rect::new(
        slot.x + gap,
        slot.bottom() - h,
        (slot.w - 2.0 * gap).max(1.0),
        h,
    )
}
pub fn draw(p: &Painter, th: &Theme, area: Rect, bars: &[Bar], hover: Option<usize>) {
    let plot = plot(area);
    let max = axis_max(bars);
    let lines = lines(bars);
    let labels = axis_labels(plot, &lines, max);
    for &(value, y) in &labels {
        p.text(
            Rect::new(area.x, y - 8.0, AXIS_WIDTH - 6.0, 16.0),
            &crate::ui::model::live::group_digits(value.round() as i64),
            TextStyle::Caption,
            th.text_secondary,
            Align::End,
        );
    }
    p.line(
        (plot.x, plot.bottom()),
        (plot.right(), plot.bottom()),
        th.card_border,
        1.0,
    );
    let grey = th.text_secondary.blend(th.background, 0.45);
    for (i, (bar, slot)) in bars.iter().zip(slots(area, bars.len())).enumerate() {
        if hover == Some(i) {
            p.fill_round(slot, 3.0, th.nav_hover);
        }
        let r = bar_rect(slot, bar.steps, max);
        match bar.style {
            Style::Empty => p.fill_rect(Rect::new(r.x, plot.bottom() - 2.0, r.w, 2.0), th.track),
            style => p.fill_round(
                Rect::new(r.x, r.y.min(plot.bottom() - 2.0), r.w, r.h.max(2.0)),
                if r.w > 6.0 { 2.0 } else { 0.0 },
                if style == Style::Partial {
                    grey
                } else {
                    th.accent
                },
            ),
        }
    }
    for line in &lines {
        if line.kind != LineKind::Current && labels.iter().all(|(v, _)| *v != line.value) {
            continue;
        }
        let y = plot.bottom() - plot.h * line.value / max;
        match line.kind {
            LineKind::Current => p.fill_rect(Rect::new(plot.x, y - 0.5, plot.w, 1.0), th.text),
            _ => dotted(p, plot.x, plot.right(), y, th.text),
        }
    }
    let labels: Vec<String> = bars.iter().map(|b| b.label.clone()).collect();
    for (i, rect) in label_layout(area, &labels) {
        p.text(
            rect,
            &bars[i].label,
            TextStyle::Caption,
            th.text_secondary,
            Align::Center,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn labels(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("10-{:02}", i % 28 + 1)).collect()
    }
    #[test]
    fn slots_tile_the_plot_without_gaps() {
        let area = Rect::new(10.0, 20.0, 348.0, 200.0);
        let s = slots(area, 30);
        let p = plot(area);
        assert_eq!(s.len(), 30);
        assert!((s[0].x - p.x).abs() < 1e-4 && (s[29].right() - p.right()).abs() < 1e-3);
        assert!(s.iter().all(|r| r.y == p.y && r.h == p.h));
        assert!(slots(area, 0).is_empty());
    }
    #[test]
    fn labels_stay_inside_the_plot_and_never_overlap_at_any_range_or_width() {
        for n in [1, 7, 30, 90] {
            for width in [260.0, 348.0, 480.0, 700.0, 1000.0] {
                let area = Rect::new(0.0, 0.0, width, 200.0);
                let plot = plot(area);
                let placed = label_layout(area, &labels(n));
                assert!(
                    placed.iter().any(|(i, _)| *i == n - 1),
                    "latest label n={n} w={width}"
                );
                for (k, (_, r)) in placed.iter().enumerate() {
                    assert!(
                        r.x >= plot.x - 0.01 && r.right() <= plot.right() + 0.01,
                        "n={n} w={width} {r:?}"
                    );
                    for (_, other) in &placed[k + 1..] {
                        assert!(
                            r.right() + 4.0 <= other.x || other.right() + 4.0 <= r.x,
                            "n={n} w={width}"
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn dense_ranges_label_fewer_bars_than_sparse_ones() {
        let area = Rect::new(0.0, 0.0, 400.0, 200.0);
        assert_eq!(label_layout(area, &labels(7)).len(), 7);
        assert!(label_layout(area, &labels(90)).len() < 15);
        assert!(label_layout(area, &[]).is_empty());
    }
    fn bars(days: &[(f32, Option<f32>)]) -> Vec<Bar> {
        days.iter()
            .map(|&(steps, goal)| Bar {
                steps,
                goal,
                style: Style::Normal,
                label: String::new(),
            })
            .collect()
    }
    fn kinds(bars: &[Bar]) -> Vec<(f32, LineKind)> {
        lines(bars).iter().map(|l| (l.value, l.kind)).collect()
    }
    #[test]
    fn todays_target_is_solid_and_earlier_targets_and_the_highest_day_are_dotted() {
        use LineKind::*;
        let b = bars(&[
            (4000.0, Some(8000.0)),
            (12961.0, Some(8000.0)),
            (9000.0, Some(10000.0)),
            (9500.0, Some(10000.0)),
        ]);
        assert_eq!(
            kinds(&b),
            [(10000.0, Current), (12961.0, Highest), (8000.0, Past)]
        );
        // Earlier targets are listed newest first.
        let b = bars(&[
            (1.0, Some(6000.0)),
            (1.0, Some(8000.0)),
            (1.0, Some(9000.0)),
        ]);
        assert_eq!(
            kinds(&b),
            [
                (9000.0, Current),
                (1.0, Highest),
                (8000.0, Past),
                (6000.0, Past)
            ]
        );
    }
    #[test]
    fn shared_values_draw_one_line_and_missing_targets_draw_none() {
        use LineKind::*;
        // Highest day equal to today's target keeps the solid line.
        assert_eq!(
            kinds(&bars(&[(10000.0, Some(8000.0)), (5.0, Some(10000.0))])),
            [(10000.0, Current), (8000.0, Past)]
        );
        // Highest day equal to an earlier target keeps that dotted target line.
        assert_eq!(
            kinds(&bars(&[(8000.0, Some(8000.0)), (5.0, Some(10000.0))])),
            [(10000.0, Current), (8000.0, Past)]
        );
        // No target today: no solid line.
        assert_eq!(
            kinds(&bars(&[(3000.0, Some(8000.0)), (2000.0, None)])),
            [(3000.0, Highest), (8000.0, Past)]
        );
        // No steps and no targets: no lines.
        assert!(lines(&bars(&[(0.0, None), (0.0, None)])).is_empty());
        assert!(lines(&[]).is_empty());
    }
    #[test]
    fn axis_labels_keep_priority_and_never_overlap() {
        let plot = Rect::new(0.0, 0.0, 100.0, 140.0);
        let line = |value, kind| Line { value, kind };
        let lines = [
            line(10000.0, LineKind::Current),
            line(10400.0, LineKind::Highest),
            line(8000.0, LineKind::Past),
            line(500.0, LineKind::Past),
        ];
        let placed = axis_labels(plot, &lines, 10400.0);
        let values: Vec<f32> = placed.iter().map(|(v, _)| *v).collect();
        // 10,400 is 5 px above 10,000 and 500 is 7 px above 0: both are dropped.
        assert_eq!(values, [10000.0, 0.0, 8000.0]);
        for (i, (_, a)) in placed.iter().enumerate() {
            for (_, b) in &placed[i + 1..] {
                assert!((a - b).abs() >= 14.0);
            }
        }
        // Without lines only zero is labelled.
        assert_eq!(axis_labels(plot, &[], 1.0), [(0.0, 140.0)]);
    }
    #[test]
    fn the_top_line_is_labelled_before_the_highest_day_below_it() {
        let plot = Rect::new(0.0, 0.0, 100.0, 140.0);
        let lines = [
            Line {
                value: 7589.0,
                kind: LineKind::Highest,
            },
            Line {
                value: 8000.0,
                kind: LineKind::Past,
            },
        ];
        let values: Vec<f32> = axis_labels(plot, &lines, 8000.0)
            .iter()
            .map(|(v, _)| *v)
            .collect();
        assert_eq!(values, [8000.0, 0.0]);
    }
    #[test]
    fn axis_covers_goals_and_bars_are_clamped() {
        let bar = |steps, goal| Bar {
            steps,
            goal,
            style: Style::Normal,
            label: String::new(),
        };
        assert_eq!(axis_max(&[]), 1.0);
        assert_eq!(axis_max(&[bar(5.0, Some(8.0)), bar(6.0, None)]), 8.0);
        let slot = Rect::new(0.0, 0.0, 20.0, 100.0);
        assert_eq!(bar_rect(slot, 50.0, 100.0).h, 50.0);
        assert_eq!(bar_rect(slot, 500.0, 100.0).h, 100.0);
        assert_eq!(bar_rect(slot, -3.0, 100.0).h, 0.0);
        assert!(bar_rect(Rect::new(0.0, 0.0, 4.0, 10.0), 1.0, 1.0).w >= 1.0);
    }
}
