//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{Edge, Island, IslandPlacement};
use smooth_core::layout::{fit_apps, grouped_row, grow, row, Item, Placed};
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
/// The strip kept free for the bar.
pub const STRIP: f32 = bar::PILL_H + MARGIN * 2.0 - 4.0;

fn edge_inset(i: Island) -> f32 {
    let rest = if i == Island::Pill { bar::PILL_H } else { bar::H };
    MARGIN + (bar::PILL_H - rest) / 2.0
}

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    arrange(st, sh, ctx, grown).0
}

/// Returns the bar and whether its panel could expand in place.
pub fn arrange(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> (Vec<(Island, Rect)>, bool) {
    let items = st.bar_islands(ctx.monitor).map(|i| Item { kind: i, w: if i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, i).0 } }).collect();
    let (placed, expanded) = if st.grouped_bar(ctx.monitor) {
        grouped(st, sh, ctx, items, grown)
    } else {
        let placed = legacy(st, sh, ctx, items, grown);
        let expanded = grown.is_some_and(|(owner, _)| placed.iter().any(|p| p.kind == owner));
        (placed, expanded)
    };
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let place = |p: Placed<Island>| {
        let h = match grown {
            Some((i, s)) if expanded && i == p.kind => s.1,
            _ if p.kind == Island::Pill => bar::pill_height(st),
            _ => bar::H,
        };
        // Panels grow away from the edge.
        let inset = edge_inset(p.kind);
        (p.kind, rect(p.x, if bottom { ctx.h - inset - h } else { inset }, p.w, h))
    };
    (placed.into_iter().map(place).collect(), expanded)
}

fn legacy(st: &State, sh: &Shared, ctx: &mut Ctx, mut items: Vec<Item<Island>>, grown: Option<(Island, (f32, f32))>) -> Vec<Placed<Island>> {
    let order = &st.cfg.bar.order;
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
    // The apps take what the others leave.
    let has_apps = items.iter().any(|i| i.kind == Island::Apps);
    let n = if has_apps { st.tasks_on(ctx.monitor).len() } else { 0 };
    let least = if has_apps { 10.0 + bar::SLOT } else { 0.0 };
    loop {
        let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + GAP).sum();
        let room = ctx.w - MARGIN * 2.0 - others + if has_apps { 0.0 } else { GAP };
        ctx.apps = fit_apps(n, bar::SLOT, least, room);
        if ctx.apps >= n.min(4) && room >= least {
            break;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first.
        let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
        let Some(out) = items.iter().filter(|i| !i.kind.fixed()).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
        items.retain(|i| i.kind != out);
    }
    for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
        i.w = bar::size(st, sh, *ctx, Island::Apps).0;
    }
    // At the end of the row, the button for the desktop goes to the corner, where Windows has its own. The rest stays in the middle.
    let corner = items.pop_if(|i| i.kind == Island::ShowDesktop).map(|i| Placed { kind: i.kind, x: (ctx.w - MARGIN - i.w).floor(), w: i.w });
    let mut placed = row(&items, ctx.w, GAP);
    let corner = corner.filter(|c| {
        let room = placed.last().is_none_or(|p| p.x + p.w + GAP <= c.x);
        if !room {
            items.push(Item { kind: c.kind, w: c.w });
            placed = row(&items, ctx.w, GAP);
        }
        room
    });
    if let Some((i, s)) = grown {
        // A panel stays over its island, and one from the side opens away from the pill.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match at.cmp(&mid) {
            Ordering::Less => 1.0,
            Ordering::Equal => 0.5,
            Ordering::Greater => 0.0,
        };
        placed = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
    }
    // Like everything next to a panel, it leaves when there is no room for both.
    placed.extend(corner.filter(|c| placed.last().is_none_or(|p| p.x + p.w + GAP <= c.x)));
    placed
}

fn grouped(st: &State, sh: &Shared, ctx: &mut Ctx, mut items: Vec<Item<Island>>, grown: Option<(Island, (f32, f32))>) -> (Vec<Placed<Island>>, bool) {
    use IslandPlacement::*;
    let n = if items.iter().any(|i| i.kind == Island::Apps) { st.tasks_on(ctx.monitor).len() } else { 0 };
    let anchor = st.cfg.bar.apps_centered(st.display_key(ctx.monitor)).then_some(Island::Apps);
    let group = |i| st.island_group(ctx.monitor, i);
    let pack = |items: &mut [Item<Island>], mut ctx: Ctx| {
        let room = ctx.w - MARGIN * 2.0 - GAP * items.len().saturating_sub(1) as f32 - items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w).sum::<f32>();
        ctx.apps = 0;
        if let Some(apps) = items.iter_mut().find(|i| i.kind == Island::Apps) {
            ctx.apps = fit_apps(n, bar::SLOT, 10.0 + bar::SLOT, room);
            apps.w = bar::size(st, sh, ctx, Island::Apps).0;
        }
        let mut groups = [Vec::new(), Vec::new(), Vec::new()];
        for &i in items.iter() {
            groups[match group(i.kind) {
                Left => 0,
                Center => 1,
                Right => 2,
            }]
            .push(i);
        }
        grouped_row(groups.each_ref().map(Vec::as_slice), anchor, ctx.w, GAP, MARGIN).map(|placed| (placed, ctx.apps))
    };

    let mid = items.iter().position(|i| i.kind == Island::Pill).unwrap_or(0);
    let mut priority: Vec<_> = items.iter().copied().enumerate().collect();
    priority.sort_by_key(|(at, i)| (i.kind == Island::Apps, i.kind == Island::Status, i.kind.fixed(), group(i.kind) != Center, std::cmp::Reverse(at.abs_diff(mid))));
    let mut give_way = priority.into_iter().map(|(_, i)| i.kind);
    let (placed, apps) = loop {
        if let Some(layout) = pack(&mut items, *ctx) {
            break layout;
        }
        // The app overflow opens first. On very narrow bars, center widgets give way before pinned widgets.
        let Some(out) = give_way.next() else {
            ctx.apps = 0;
            return (Vec::new(), false);
        };
        items.retain(|i| i.kind != out);
    };
    if let Some((owner, (w, h))) = grown {
        if let Some(item) = items.iter_mut().find(|i| i.kind == owner).filter(|_| h + edge_inset(owner) <= ctx.h - MARGIN) {
            item.w = w;
            if let Some((placed, apps)) = pack(&mut items, *ctx) {
                ctx.apps = apps;
                return (placed, true);
            }
        }
    }
    ctx.apps = apps;
    (placed, false)
}

/// Keep the whole row clear, even when a notification makes the pill taller.
pub fn popover(st: &State, ctx: Ctx, from: Rect, size: (f32, f32)) -> Rect {
    let gap = if st.cfg.bar.magnify { 16.0 } else { 10.0 };
    let height = if st.island_visible(ctx.monitor, Island::Pill) { bar::pill_height(st) } else { bar::H };
    let inset = MARGIN + height + gap;
    let w = size.0.min((ctx.w - 2.0 * MARGIN).max(1.0));
    let h = size.1.min((ctx.h - inset - MARGIN).max(1.0));
    let x = (from.cx() - w / 2.0).clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let y = if st.cfg.bar.edge == Edge::Bottom { ctx.h - inset - h } else { inset };
    rect(x, y, w, h)
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let bottom = ctx.h - MARGIN - bar::PILL_H;
    let y = if st.cfg.bar.edge == Edge::Bottom { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(MARGIN + bar::PILL_H - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    if if bottom { y > ctx.h - STRIP } else { y < STRIP } {
        return above(st, ctx, rect(x, if bottom { ctx.h - STRIP } else { STRIP }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        (Ctx { apps: 0, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }

    fn island_rect(row: &[(Island, Rect)], i: Island) -> Rect {
        row.iter().find(|p| p.0 == i).unwrap().1
    }

    fn assert_clear(row: &[(Island, Rect)], ctx: Ctx) {
        assert!(row.windows(2).all(|p| p[0].1.right() + GAP <= p[1].1.x), "{row:?}");
        for (_, r) in row {
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() <= ctx.h - MARGIN, "{r:?}");
        }
    }

    #[test]
    fn pinned_islands_and_apps_hold_position_as_apps_and_the_pill_grow() {
        use Island::*;
        use IslandPlacement::*;
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.5, 1080.0);
        st.cfg.bar.order = vec![Cpu, Pill, Apps, DeviceBatteries, Status, ShowDesktop];
        st.cfg.bar.center_apps = true;
        st.cfg.bar.set_placement(None, Cpu, Some(Left));
        st.cfg.bar.set_placement(None, Status, Some(Right));
        st.cfg.bar.set_placement(None, DeviceBatteries, Some(Right));
        st.device_batteries = Some(vec![smooth_core::device_battery::Reading { name: "Headphones".into(), percent: Some(55), ..Default::default() }]);
        for edge in [Edge::Top, Edge::Bottom] {
            st.cfg.bar.edge = edge;
            st.user = "Ada".into();
            st.tasks.clear();
            let before = islands(&st, &sh, &mut ctx, None);
            st.user = "Alexandria".into();
            st.tasks = (0..5).map(|id| smooth_core::tasks::Task { id: id.to_string(), ..Default::default() }).collect();
            let after = islands(&st, &sh, &mut ctx, None);
            assert_clear(&after, ctx);
            assert_ne!(island_rect(&before, Pill).w, island_rect(&after, Pill).w);
            assert_ne!(island_rect(&before, Apps).w, island_rect(&after, Apps).w);
            for i in [Cpu, DeviceBatteries, Status, ShowDesktop] {
                assert_eq!(island_rect(&before, i), island_rect(&after, i));
            }
            assert_eq!(island_rect(&after, Cpu).x, MARGIN);
            assert_eq!(island_rect(&after, Apps).cx(), ctx.w / 2.0);
            assert_eq!(island_rect(&after, ShowDesktop).right(), ctx.w - MARGIN);
            assert_eq!(island_rect(&after, Status).right() + GAP, island_rect(&after, ShowDesktop).x);
        }
    }

    #[test]
    fn opening_a_panel_keeps_the_edges_and_floats_when_the_row_cannot_fit() {
        use Island::*;
        use IslandPlacement::*;
        let sh = shared();
        let (mut ctx, mut st) = screen(1400.0, 840.0);
        st.cfg.bar.order = vec![Cpu, Pill, Apps, Status, ShowDesktop];
        st.cfg.bar.set_placement(None, Cpu, Some(Left));
        st.cfg.bar.set_placement(None, Status, Some(Right));
        st.cfg.bar.center_apps = true;
        for edge in [Edge::Top, Edge::Bottom] {
            st.cfg.bar.edge = edge;
            let closed = islands(&st, &sh, &mut ctx, None);
            let (opened, expanded) = arrange(&st, &sh, &mut ctx, Some((Pill, (440.0, 630.0))));
            assert!(expanded);
            assert_clear(&opened, ctx);
            for i in [Cpu, Status, ShowDesktop] {
                assert_eq!(island_rect(&opened, i), island_rect(&closed, i));
            }
            let (pill, panel) = (island_rect(&closed, Pill), island_rect(&opened, Pill));
            assert_eq!((panel.w, panel.h), (440.0, 630.0));
            match edge {
                Edge::Top => assert_eq!(panel.y, pill.y),
                Edge::Bottom => assert_eq!(panel.bottom(), pill.bottom()),
            }

            let (opened, expanded) = arrange(&st, &sh, &mut ctx, Some((Status, (360.0, 560.0))));
            assert!(expanded);
            assert_clear(&opened, ctx);
            assert_eq!(island_rect(&opened, Status).right(), island_rect(&closed, Status).right());

            for w in [700.0, 500.0, 330.0] {
                let mut narrow = Ctx { w, ..ctx };
                let closed = islands(&st, &sh, &mut narrow, None);
                let (bar, expanded) = arrange(&st, &sh, &mut narrow, Some((Pill, (760.0, 630.0))));
                assert!(!expanded);
                assert_eq!(bar, closed);
                assert_clear(&bar, narrow);
                let panel = popover(&st, narrow, bar[0].1, (760.0, 630.0));
                assert_clear(&[(Pill, panel)], narrow);
                assert!(bar.iter().all(|(_, r)| panel.y >= r.bottom() || panel.bottom() <= r.y));
            }
        }
    }

    #[test]
    fn placement_overrides_compose_with_visibility_on_each_display() {
        use Island::*;
        use IslandPlacement::*;
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.displays.push(smooth_platform::util::Monitor { id: 2, name: "DISPLAY2".into(), key: "external".into(), model: String::new(), x: 1920, y: 0, w: 1920, h: 1080, scale: 1.0, primary: false });
        st.cfg.bar.order = vec![Pill, Apps, Status, DeviceBatteries, ShowDesktop];
        st.cfg.bar.set_placement(None, Status, Some(Right));
        st.cfg.bar.set_placement(Some("external"), Status, Some(Left));
        st.cfg.bar.set_placement(Some("external"), ShowDesktop, Some(Center));
        st.cfg.bar.set_island_visible("external", Pill, false);
        st.cfg.bar.displays.get_mut("external").unwrap().center_apps = Some(true);
        let main = islands(&st, &sh, &mut ctx, None);
        ctx.monitor = 2;
        let external = islands(&st, &sh, &mut ctx, None);
        assert_clear(&external, ctx);
        assert_eq!(island_rect(&main, ShowDesktop).right(), ctx.w - MARGIN);
        assert_eq!(island_rect(&external, Status).x, MARGIN);
        assert_eq!(island_rect(&external, Apps).cx(), ctx.w / 2.0);
        assert!(island_rect(&external, ShowDesktop).right() < ctx.w - MARGIN);
        assert!(!external.iter().any(|(i, _)| *i == Pill));
    }

    #[test]
    fn hidden_islands_take_no_room_on_their_screen() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.displays.push(smooth_platform::util::Monitor { id: 2, name: "DISPLAY2".into(), key: "external".into(), model: String::new(), x: 1920, y: 0, w: 1920, h: 1080, scale: 1.0, primary: false });
        st.cfg.bar.set_island_visible("external", Island::Apps, false);
        st.cfg.bar.set_island_visible("external", Island::Cpu, false);
        st.cfg.bar.set_island_visible("external", Island::Pill, false);
        st.cfg.bar.set_island_enabled(Island::Status, false);
        let primary = islands(&st, &sh, &mut ctx, None);
        assert!(primary.iter().any(|(i, _)| *i == Island::Apps));
        assert!(primary.iter().any(|(i, _)| *i == Island::Cpu));
        assert!(primary.iter().any(|(i, _)| *i == Island::Pill));
        assert!(!primary.iter().any(|(i, _)| *i == Island::Status));

        ctx.monitor = 2;
        let external = islands(&st, &sh, &mut ctx, None);
        assert!(!external.iter().any(|(i, _)| matches!(i, Island::Apps | Island::Cpu | Island::Status | Island::Pill)));
        let span = |row: &[(Island, Rect)]| row.last().unwrap().1.right() - row[0].1.x;
        assert!(span(&external) < span(&primary));

        st.cfg.bar.set_island_enabled(Island::Pill, false);
        st.cfg.bar.set_island_visible("external", Island::Pill, true);
        assert!(islands(&st, &sh, &mut ctx, None).iter().any(|(i, _)| *i == Island::Pill));
        assert!(!islands(&st, &sh, &mut screen(1920.0, 1080.0).0, None).iter().any(|(i, _)| *i == Island::Pill));

        for &i in Island::ALL {
            st.cfg.bar.set_island_enabled(i, false);
        }
        assert!(islands(&st, &sh, &mut ctx, None).is_empty());
        assert!(!st.has_islands(ctx.monitor));
    }

    #[test]
    fn input_language_changes_keep_the_bar_in_place() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let hidden = islands(&st, &sh, &mut ctx, None);
        st.cfg.general.input_layout = true;
        assert_eq!(islands(&st, &sh, &mut ctx, None), hidden);

        st.input_layout = Some(smooth_platform::input_layout::Label { code: "EN".into(), name: "English".into() });
        let shown = islands(&st, &sh, &mut ctx, None);
        assert_ne!(shown, hidden);
        st.input_layout = Some(smooth_platform::input_layout::Label { code: "SYR".into(), name: "Syriac".into() });
        assert_eq!(islands(&st, &sh, &mut ctx, None), shown);

        st.cfg.general.input_layout = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), hidden);
    }

    #[test]
    fn tray_only_takes_space_for_visible_pins() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let original = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        let mut icon = smooth_platform::tray::Icon::default();
        icon.pin_key = "app:chat:1".into();
        icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        st.tray.push(icon);
        let shown = islands(&st, &sh, &mut ctx, None);
        assert!(shown.iter().any(|(i, r)| *i == Island::Tray && r.w > 0.0));
        st.tray[0].hidden = true;
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        st.tray[0].hidden = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), shown);
        for i in 2..=30 {
            let mut other = st.tray[0].clone();
            other.pin_key = format!("app:chat:{i}");
            st.cfg.bar.toggle_tray_pin(&other.pin_key);
            st.tray.push(other);
        }
        let width = bar::size(&st, &sh, ctx, Island::Tray).0;
        assert!(width > 42.0 && width <= ctx.w * 0.2);
    }

    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    #[test]
    fn popovers_clear_the_bar_on_both_edges() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0), (540.0, 960.0)] {
            let (mut ctx, mut st) = screen(w, h);
            for edge in [Edge::Bottom, Edge::Top] {
                st.cfg.bar.edge = edge;
                let row = islands(&st, &sh, &mut ctx, None);
                for (_, from) in &row {
                    for size in [(640.0, 740.0), (800.0, 478.0), (384.0, 500.0)] {
                        let r = popover(&st, ctx, *from, size);
                        assert!(r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h}");
                        for (_, island) in &row {
                            match edge {
                                Edge::Bottom => assert!(r.bottom() + 10.0 <= island.y),
                                Edge::Top => assert!(r.y >= island.bottom() + 10.0),
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn start_and_search_share_an_anchor() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.magnify = false;
        let button = rect(902.0, 1033.0, 36.0, 32.0);
        for size in [(640.0, 615.0), (800.0, 478.0)] {
            let r = popover(&st, ctx, button, size);
            assert_eq!((r.w, r.h), size);
            assert_eq!(r.cx(), button.cx());
            assert_eq!(r.bottom(), ctx.h - MARGIN - bar::PILL_H - 10.0);
        }
    }
    #[test]
    fn the_button_for_the_desktop_goes_to_the_corner() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1536.4, 864.0);
        let before = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.order.push(Island::ShowDesktop);
        let mut after = islands(&st, &sh, &mut ctx, None);
        let (i, r) = after.pop().unwrap();
        assert_eq!((i, r.w, r.h), (Island::ShowDesktop, bar::H, bar::H));
        assert!((ctx.w - MARGIN - 1.0..=ctx.w - MARGIN).contains(&r.right()));
        assert_eq!(after, before, "the others do not make room for it");
        // It gives way to a panel that needs its place.
        for (w, stays) in [(300.0, true), (1500.0, false)] {
            let v = islands(&st, &sh, &mut ctx, Some((Island::Pill, (w, 500.0))));
            assert_eq!(v.iter().any(|(i, _)| *i == Island::ShowDesktop), stays);
        }
        // Anywhere else, and without room to stand apart, it is one of the row.
        st.cfg.bar.order.rotate_right(1);
        let v = islands(&st, &sh, &mut ctx, None);
        assert_eq!((v[0].0, v[0].1.right() + GAP), (Island::ShowDesktop, v[1].1.x));
        st.cfg.bar.order.rotate_left(1);
        let w = before.last().unwrap().1.right() - before[0].1.x + 2.0 * MARGIN + GAP + bar::H;
        let v = islands(&st, &sh, &mut screen(w, 864.0).0, None);
        assert_eq!(v[v.len() - 2].1.right() + GAP, v[v.len() - 1].1.x);
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        // One that may stand apart from the row has a test of its own.
        st.cfg.bar.order = Island::ALL.iter().copied().filter(|i| *i != Island::ShowDesktop).collect();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
