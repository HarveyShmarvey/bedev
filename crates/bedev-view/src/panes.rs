//! The panes the window is divided into: their kinds, how they are
//! arranged, and how they first stand.

use crate::words;
use iced::widget::pane_grid::{Axis, Configuration, Node, Pane, State};

/// The kinds of pane. Each kind has its word here and its contents in
/// `Window::pane`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The project's statements, to choose from.
    Outline,
    /// What the chosen statement says.
    Properties,
    /// The 3D view.
    View,
    /// The project's text.
    Text,
    /// The project's program.
    Program,
    /// How the window looks: its theme, its clouds and its colours.
    Look,
    /// What checking says of the whole project, and what an import could
    /// not say.
    Report,
    /// The sheet of a setup's program: what is read at the machine
    /// before it is run.
    Sheet,
}

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Outline,
        Kind::Properties,
        Kind::View,
        Kind::Text,
        Kind::Program,
        Kind::Look,
        Kind::Report,
        Kind::Sheet,
    ];

    /// The kinds the chosen statement is lit in.
    pub const LIT: [Kind; 3] = [Kind::Outline, Kind::Text, Kind::Program];

    /// Every pane other than the 3D view, in top-bar toggle order.
    pub const TOGGLEABLE: [Kind; 7] = [
        Kind::Outline,
        Kind::Properties,
        Kind::Text,
        Kind::Program,
        Kind::Sheet,
        Kind::Report,
        Kind::Look,
    ];

    /// What the pane is called at its top.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Outline => words::panes::OUTLINE,
            Kind::Properties => words::panes::PROPERTIES,
            Kind::View => words::panes::VIEW_3D,
            Kind::Text => words::panes::TEXT,
            Kind::Program => words::panes::PROGRAM,
            Kind::Look => words::panes::LOOK,
            Kind::Report => words::panes::REPORT,
            Kind::Sheet => words::panes::SHEET,
        }
    }

    /// The word the kind is remembered by, which has no space in it.
    pub fn token(self) -> &'static str {
        match self {
            Kind::Outline => "outline",
            Kind::Properties => "properties",
            Kind::View => "view",
            Kind::Text => "text",
            Kind::Program => "program",
            Kind::Look => "look",
            Kind::Report => "report",
            Kind::Sheet => "sheet",
        }
    }

    /// The kind remembered by this word, if one is.
    pub fn of(token: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.token() == token)
    }
}

/// Which non-view panes are hidden. The 3D view is never hidden.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hidden([bool; 8]);

impl Hidden {
    pub fn is(self, kind: Kind) -> bool {
        kind != Kind::View && self.0[kind as usize]
    }

    /// Sets whether `kind` is hidden. Returns true when it changed.
    pub fn set(&mut self, kind: Kind, hide: bool) -> bool {
        if kind == Kind::View {
            return false;
        }
        let slot = &mut self.0[kind as usize];
        let changed = *slot != hide;
        *slot = hide;
        changed
    }

    pub fn is_empty(self) -> bool {
        !self.0.iter().any(|h| *h)
    }

    /// Tokens of every hidden pane, in [`Kind::ALL`] order.
    pub fn tokens(self) -> Vec<&'static str> {
        Kind::ALL
            .into_iter()
            .filter(|k| self.is(*k))
            .map(Kind::token)
            .collect()
    }
}

/// What stands in one place of the window: one pane, or several merged
/// into one with a tab for each, of which one is in front and shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tabs {
    /// The kinds of pane, in the order of their tabs. Never empty.
    pub kinds: Vec<Kind>,
    /// Which of them is in front.
    pub front: usize,
}

impl Tabs {
    pub fn one(kind: Kind) -> Self {
        Self {
            kinds: vec![kind],
            front: 0,
        }
    }

    /// The kind of pane in front.
    pub fn shown(&self) -> Kind {
        self.kinds[self.front.min(self.kinds.len() - 1)]
    }
}

/// How the panes are arranged: the window divided in two again and again,
/// with tabs in each place.
#[derive(Debug, Clone, PartialEq)]
pub enum Arrangement {
    Split {
        /// Which way the line between the two halves runs.
        axis: Axis,
        /// The share of the room the first half takes.
        ratio: f32,
        /// The left or upper half, then the right or lower.
        a: Box<Arrangement>,
        b: Box<Arrangement>,
    },
    Tabs(Tabs),
}

/// The share of the window's width the outline first takes.
const OUTLINE: f32 = 0.24;

/// The share of the outline's column the outline itself first takes, the
/// properties having the rest.
const OVER_PROPERTIES: f32 = 0.5;

/// The share of the room beside the outline the 3D view first takes, the
/// texts having the rest.
const VIEW: f32 = 0.58;

/// The least and the most of its room one half of a divided place takes.
const SHARES: (f32, f32) = (0.02, 0.98);

fn split(axis: Axis, ratio: f32, a: Arrangement, b: Arrangement) -> Arrangement {
    Arrangement::Split {
        axis,
        ratio,
        a: Box::new(a),
        b: Box::new(b),
    }
}

fn tabs(kinds: &[Kind]) -> Arrangement {
    Arrangement::Tabs(Tabs {
        kinds: kinds.to_vec(),
        front: 0,
    })
}

impl Arrangement {
    /// The panes as a window opens with them when nothing is remembered.
    /// On a project: the outline on the left with the look behind it, and
    /// the properties alone under them so auto-collapsing properties gives
    /// the outline the full column; the 3D view in the middle; and on the
    /// right the text over the program, with the sheet and the report
    /// behind that. With
    /// no project there is nothing for the others to show, and only the
    /// outline, the look and the 3D view are opened.
    pub fn first(project: bool) -> Self {
        let (left, right) = if project {
            (
                split(
                    Axis::Horizontal,
                    OVER_PROPERTIES,
                    tabs(&[Kind::Outline, Kind::Look]),
                    tabs(&[Kind::Properties]),
                ),
                split(
                    Axis::Vertical,
                    VIEW,
                    tabs(&[Kind::View]),
                    split(
                        Axis::Horizontal,
                        0.5,
                        tabs(&[Kind::Text]),
                        tabs(&[Kind::Program, Kind::Sheet, Kind::Report]),
                    ),
                ),
            )
        } else {
            (tabs(&[Kind::Outline, Kind::Look]), tabs(&[Kind::View]))
        };
        split(Axis::Vertical, OUTLINE, left, right)
    }

    /// How the panes of a grid stand.
    pub fn of(state: &State<Tabs>) -> Option<Self> {
        fn walk(node: &Node, state: &State<Tabs>) -> Option<Arrangement> {
            Some(match node {
                Node::Split {
                    axis, ratio, a, b, ..
                } => split(*axis, *ratio, walk(a, state)?, walk(b, state)?),
                Node::Pane(pane) => Arrangement::Tabs(state.get(*pane)?.clone()),
            })
        }
        walk(state.layout(), state)
    }

    /// A grid whose panes stand so.
    pub fn state(&self) -> State<Tabs> {
        fn walk(arrangement: &Arrangement) -> Configuration<Tabs> {
            match arrangement {
                Arrangement::Split { axis, ratio, a, b } => Configuration::Split {
                    axis: *axis,
                    ratio: *ratio,
                    a: Box::new(walk(a)),
                    b: Box::new(walk(b)),
                },
                Arrangement::Tabs(tabs) => Configuration::Pane(tabs.clone()),
            }
        }
        State::with_configuration(walk(self))
    }

    /// Every place there are tabs, from the left and the top.
    fn places(&mut self) -> Vec<&mut Tabs> {
        match self {
            Arrangement::Split { a, b, .. } => {
                let mut places = a.places();
                places.extend(b.places());
                places
            }
            Arrangement::Tabs(tabs) => vec![tabs],
        }
    }

    /// The arrangement made whole, so that a window can open with it:
    /// every share within what a divider can be dragged back from, every
    /// tab in front one that is there, and a kind of pane it lacks behind
    /// the first tabs, but the sheet, which goes behind the program it is
    /// of, where that is. Nothing when a place has no tab, or a kind of
    /// pane stands twice.
    pub fn whole(mut self) -> Option<Self> {
        fn shares(arrangement: &mut Arrangement) {
            if let Arrangement::Split { ratio, a, b, .. } = arrangement {
                *ratio = if ratio.is_finite() {
                    ratio.clamp(SHARES.0, SHARES.1)
                } else {
                    0.5
                };
                shares(a);
                shares(b);
            }
        }
        shares(&mut self);
        let mut places = self.places();
        let mut seen = Vec::new();
        for tabs in &mut places {
            if tabs.kinds.is_empty() {
                return None;
            }
            tabs.front = tabs.front.min(tabs.kinds.len() - 1);
            for kind in &tabs.kinds {
                if seen.contains(kind) {
                    return None;
                }
                seen.push(*kind);
            }
        }
        if !seen.contains(&Kind::Sheet) {
            let program = |tabs: &&mut &mut Tabs| tabs.kinds.contains(&Kind::Program);
            if let Some(tabs) = places.iter_mut().find(program) {
                let after = tabs.kinds.iter().position(|kind| *kind == Kind::Program);
                let at = after.map_or(tabs.kinds.len(), |at| at + 1);
                tabs.kinds.insert(at, Kind::Sheet);
                if tabs.front >= at {
                    tabs.front += 1;
                }
                seen.push(Kind::Sheet);
            }
        }
        let lacking = Kind::ALL.into_iter().filter(|kind| !seen.contains(kind));
        places.first_mut()?.kinds.extend(lacking);
        Some(self)
    }

    /// True when at least one pane inside this subtree is not hidden.
    fn has_visible(&self, hidden: Hidden) -> bool {
        match self {
            Arrangement::Tabs(tabs) => tabs.kinds.iter().any(|k| !hidden.is(*k)),
            Arrangement::Split { a, b, .. } => a.has_visible(hidden) || b.has_visible(hidden),
        }
    }

    /// Projects this full arrangement onto only the panes not in `hidden`,
    /// collapsing empty splits while keeping surviving split ratios and front
    /// tabs intact.
    pub fn visible(&self, hidden: Hidden) -> Option<Self> {
        match self {
            Arrangement::Tabs(tabs) => {
                let shown = tabs.shown();
                let kinds: Vec<Kind> = tabs
                    .kinds
                    .iter()
                    .copied()
                    .filter(|k| !hidden.is(*k))
                    .collect();
                if kinds.is_empty() {
                    return None;
                }
                let front = kinds.iter().position(|k| *k == shown).unwrap_or(0);
                Some(Arrangement::Tabs(Tabs { kinds, front }))
            }
            Arrangement::Split { axis, ratio, a, b } => {
                match (a.visible(hidden), b.visible(hidden)) {
                    (Some(a), Some(b)) => Some(Arrangement::Split {
                        axis: *axis,
                        ratio: *ratio,
                        a: Box::new(a),
                        b: Box::new(b),
                    }),
                    (Some(only), None) | (None, Some(only)) => Some(only),
                    (None, None) => None,
                }
            }
        }
    }

    /// Brings `kind` to the front of whichever tab group holds it. Returns
    /// true when another tab was in front there.
    pub fn set_front(&mut self, kind: Kind) -> bool {
        match self {
            Arrangement::Tabs(tabs) => {
                if let Some(at) = tabs.kinds.iter().position(|k| *k == kind) {
                    if tabs.front != at {
                        tabs.front = at;
                        return true;
                    }
                }
                false
            }
            Arrangement::Split { a, b, .. } => a.set_front(kind) || b.set_front(kind),
        }
    }

    /// Syncs divider ratios and active tabs (or structural drag/split edits)
    /// from the visible `state` back into this full arrangement without losing
    /// hidden panes.
    pub fn sync_from(&mut self, state: &State<Tabs>, hidden: Hidden) {
        let Some(vis) = Arrangement::of(state) else {
            return;
        };
        if hidden.is_empty() {
            *self = vis;
            return;
        }
        fn sync_tree(full: &mut Arrangement, vis: &Arrangement, hidden: Hidden) -> bool {
            match full {
                Arrangement::Tabs(full_tabs) => {
                    let Arrangement::Tabs(vis_tabs) = vis else {
                        return false;
                    };
                    let expected: Vec<Kind> = full_tabs
                        .kinds
                        .iter()
                        .copied()
                        .filter(|k| !hidden.is(*k))
                        .collect();
                    if expected != vis_tabs.kinds {
                        return false;
                    }
                    let shown = vis_tabs.shown();
                    if let Some(at) = full_tabs.kinds.iter().position(|k| *k == shown) {
                        full_tabs.front = at;
                    }
                    true
                }
                Arrangement::Split { axis, ratio, a, b } => {
                    match (a.has_visible(hidden), b.has_visible(hidden)) {
                        (true, true) => {
                            let Arrangement::Split {
                                axis: va,
                                ratio: vr,
                                a: va_node,
                                b: vb_node,
                            } = vis
                            else {
                                return false;
                            };
                            if *axis != *va {
                                return false;
                            }
                            *ratio = *vr;
                            sync_tree(a, va_node, hidden) && sync_tree(b, vb_node, hidden)
                        }
                        (true, false) => sync_tree(a, vis, hidden),
                        (false, true) => sync_tree(b, vis, hidden),
                        (false, false) => false,
                    }
                }
            }
        }
        if !sync_tree(self, &vis, hidden) {
            if let Some(whole) = vis.whole() {
                *self = whole;
            }
        }
    }
}

/// True when `kind` is currently the front tab of some visible pane.
pub fn is_shown(state: &State<Tabs>, kind: Kind) -> bool {
    state.iter().any(|(_, tabs)| tabs.shown() == kind)
}

/// Merges one pane of a grid into another: its tabs go behind the
/// other's, and of them the one that was in front is now in front of all.
/// Nothing changes when either is not there, or both are one.
pub fn merge(state: &mut State<Tabs>, pane: Pane, onto: Pane) {
    if pane == onto || state.get(onto).is_none() {
        return;
    }
    let Some((moved, _)) = state.close(pane) else {
        return;
    };
    if let Some(tabs) = state.get_mut(onto) {
        tabs.front = tabs.kinds.len() + moved.front;
        tabs.kinds.extend(moved.kinds);
    }
}

/// Brings a kind of pane to the front of the pane it is a tab of. True
/// when another tab was in front there.
pub fn front(state: &mut State<Tabs>, kind: Kind) -> bool {
    let found = state.iter().find_map(|(pane, tabs)| {
        let tab = tabs.kinds.iter().position(|has| *has == kind)?;
        Some((*pane, tab))
    });
    found.is_some_and(|(pane, tab)| show(state, pane, tab))
}

/// Brings a tab of a pane to the front. True when another was in front.
pub fn show(state: &mut State<Tabs>, pane: Pane, tab: usize) -> bool {
    match state.get_mut(pane) {
        Some(tabs) if tab < tabs.kinds.len() && tabs.front != tab => {
            tabs.front = tab;
            true
        }
        _ => false,
    }
}

/// Splits the tab in front of a pane out into a pane of its own, under
/// the one it leaves, where the tab that stood before it is now in front.
/// The new pane, or nothing when the pane has one tab and nothing changes.
pub fn split_out(state: &mut State<Tabs>, pane: Pane) -> Option<Pane> {
    let tabs = state.get_mut(pane).filter(|tabs| tabs.kinds.len() > 1)?;
    let front = tabs.front.min(tabs.kinds.len() - 1);
    let kind = tabs.kinds.remove(front);
    tabs.front = front.saturating_sub(1);
    let (new, _) = state.split(Axis::Horizontal, pane, Tabs::one(kind))?;
    Some(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pane of a grid that holds a kind.
    fn holding(state: &State<Tabs>, kind: Kind) -> Pane {
        let found = state.iter().find(|(_, tabs)| tabs.kinds.contains(&kind));
        *found.expect("the kind is in the grid").0
    }

    fn kinds(state: &State<Tabs>, pane: Pane) -> (Vec<Kind>, Kind) {
        let tabs = state.get(pane).expect("the pane is in the grid");
        (tabs.kinds.clone(), tabs.shown())
    }

    /// Every kind of pane a grid holds, however often.
    fn all(state: &State<Tabs>) -> Vec<Kind> {
        let mut all: Vec<Kind> = state
            .iter()
            .flat_map(|(_, tabs)| tabs.kinds.clone())
            .collect();
        all.sort_by_key(|kind| kind.word());
        all
    }

    #[test]
    fn a_window_opens_every_kind_of_pane_once_on_a_project() {
        let state = Arrangement::first(true).state();
        let mut every = Kind::ALL.to_vec();
        every.sort_by_key(|kind| kind.word());
        assert_eq!(all(&state), every);
        assert_eq!(state.len(), 5);
        // The look is behind the outline so auto-collapsing properties
        // gives the outline the full left column.
        let pane = holding(&state, Kind::Look);
        assert_eq!(
            kinds(&state, pane),
            (vec![Kind::Outline, Kind::Look], Kind::Outline)
        );

        let none = Arrangement::first(false).state();
        assert_eq!(all(&none), [Kind::View, Kind::Look, Kind::Outline]);
    }

    #[test]
    fn a_pane_dropped_on_the_middle_of_another_is_merged_into_it() {
        let mut state = Arrangement::first(true).state();
        let (text, program) = (holding(&state, Kind::Text), holding(&state, Kind::Program));
        merge(&mut state, program, text);
        assert_eq!(state.len(), 4);
        assert_eq!(
            kinds(&state, text),
            (
                vec![Kind::Text, Kind::Program, Kind::Sheet, Kind::Report],
                Kind::Program
            )
        );
        assert!(state.get(program).is_none());

        // A pane with tabs of its own brings them all, the one in front
        // of them in front.
        let look = holding(&state, Kind::Look);
        merge(&mut state, look, text);
        assert_eq!(
            kinds(&state, text),
            (
                vec![
                    Kind::Text,
                    Kind::Program,
                    Kind::Sheet,
                    Kind::Report,
                    Kind::Outline,
                    Kind::Look
                ],
                Kind::Outline
            )
        );
        assert_eq!(all(&state), all(&Arrangement::first(true).state()));

        // Merged into itself, or with a pane that is gone, nothing changes.
        let before = Arrangement::of(&state);
        merge(&mut state, text, text);
        merge(&mut state, program, text);
        merge(&mut state, text, program);
        assert_eq!(Arrangement::of(&state), before);
    }

    #[test]
    fn every_pane_can_be_merged_into_one() {
        let mut state = Arrangement::first(true).state();
        let view = holding(&state, Kind::View);
        let others: Vec<Pane> = state.iter().map(|(pane, _)| *pane).collect();
        for pane in others {
            merge(&mut state, pane, view);
        }
        assert_eq!(state.len(), 1);
        assert_eq!(kinds(&state, view).0.len(), Kind::ALL.len());
        assert!(matches!(
            Arrangement::of(&state),
            Some(Arrangement::Tabs(_))
        ));
    }

    #[test]
    fn a_tab_pressed_is_shown() {
        let mut state = Arrangement::first(true).state();
        let pane = holding(&state, Kind::Look);
        assert!(show(&mut state, pane, 1));
        assert_eq!(kinds(&state, pane).1, Kind::Look);
        // The tab in front already, and a tab that is not there.
        assert!(!show(&mut state, pane, 1));
        assert!(!show(&mut state, pane, 2));
        assert_eq!(kinds(&state, pane).1, Kind::Look);
        assert!(show(&mut state, pane, 0));
        assert_eq!(kinds(&state, pane).1, Kind::Outline);

        // A kind of pane is brought to the front wherever it is a tab.
        assert!(front(&mut state, Kind::Report));
        let pane = holding(&state, Kind::Report);
        assert_eq!(kinds(&state, pane).1, Kind::Report);
        assert!(!front(&mut state, Kind::Report));
        assert!(!front(&mut state, Kind::View));
    }

    #[test]
    fn the_tab_in_front_is_split_out_into_a_pane_of_its_own() {
        let mut state = Arrangement::first(true).state();
        let pane = holding(&state, Kind::Look);
        show(&mut state, pane, 1);
        let new = split_out(&mut state, pane).expect("the pane has two tabs");
        assert_eq!(state.len(), 6);
        assert_eq!(kinds(&state, pane), (vec![Kind::Outline], Kind::Outline));
        assert_eq!(kinds(&state, new), (vec![Kind::Look], Kind::Look));
        assert_eq!(all(&state), all(&Arrangement::first(true).state()));

        // A pane with one tab stays as it is.
        assert_eq!(split_out(&mut state, pane), None);
        assert_eq!(split_out(&mut state, new), None);
        assert_eq!(state.len(), 6);

        // Merged again and the first tab split out, the second is in front.
        merge(&mut state, new, pane);
        show(&mut state, pane, 0);
        let new = split_out(&mut state, pane).expect("the pane has two tabs");
        assert_eq!(kinds(&state, pane), (vec![Kind::Look], Kind::Look));
        assert_eq!(kinds(&state, new).1, Kind::Outline);
    }

    #[test]
    fn an_arrangement_is_what_a_grid_made_from_it_says_it_is() {
        for project in [true, false] {
            let first = Arrangement::first(project);
            assert_eq!(Arrangement::of(&first.state()), Some(first));
        }
        // The first arrangement on a project lacks nothing.
        let first = Arrangement::first(true);
        assert_eq!(first.clone().whole(), Some(first));
    }

    #[test]
    fn an_arrangement_is_made_whole_or_refused() {
        // A kind of pane it lacks goes behind the first tabs.
        let lacking = split(
            Axis::Vertical,
            7.0,
            Arrangement::Tabs(Tabs {
                kinds: vec![Kind::View, Kind::Text],
                front: 5,
            }),
            tabs(&[Kind::Outline]),
        );
        let whole = lacking.whole().expect("it can be made whole");
        let Arrangement::Split { ratio, a, .. } = &whole else {
            panic!("it is still divided");
        };
        assert_eq!(*ratio, SHARES.1);
        assert_eq!(
            **a,
            Arrangement::Tabs(Tabs {
                kinds: vec![
                    Kind::View,
                    Kind::Text,
                    Kind::Properties,
                    Kind::Program,
                    Kind::Look,
                    Kind::Report,
                    Kind::Sheet
                ],
                front: 1,
            })
        );
        // The sheet an arrangement lacks goes behind the program it is
        // of, and the tab in front stays in front.
        let before = split(
            Axis::Vertical,
            0.5,
            tabs(&[Kind::View, Kind::Outline, Kind::Properties, Kind::Look]),
            Arrangement::Tabs(Tabs {
                kinds: vec![Kind::Text, Kind::Program, Kind::Report],
                front: 2,
            }),
        );
        let Some(Arrangement::Split { b, .. }) = before.whole() else {
            panic!("it is still divided");
        };
        assert_eq!(
            *b,
            Arrangement::Tabs(Tabs {
                kinds: vec![Kind::Text, Kind::Program, Kind::Sheet, Kind::Report],
                front: 3,
            })
        );

        let twice = split(
            Axis::Vertical,
            0.5,
            tabs(&[Kind::View]),
            tabs(&[Kind::Text, Kind::View]),
        );
        assert_eq!(twice.whole(), None);
        let empty = split(Axis::Vertical, 0.5, tabs(&[Kind::View]), tabs(&[]));
        assert_eq!(empty.whole(), None);
        let unsure = split(
            Axis::Vertical,
            f32::NAN,
            tabs(&[Kind::View]),
            tabs(&[Kind::Text]),
        );
        assert!(matches!(
            unsure.whole(),
            Some(Arrangement::Split { ratio, .. }) if ratio == 0.5
        ));
    }

    #[test]
    fn hiding_panes_collapses_empty_splits_and_sync_preserves_hidden_slots() {
        let mut full = Arrangement::first(true);
        let mut hidden = Hidden::default();
        // View can never be hidden.
        assert!(!hidden.set(Kind::View, true));
        assert!(!hidden.is(Kind::View));

        // Hiding the entire right column leaves only Outline / Properties+Look and View.
        assert!(hidden.set(Kind::Text, true));
        assert!(hidden.set(Kind::Program, true));
        assert!(hidden.set(Kind::Report, true));
        assert!(hidden.set(Kind::Sheet, true));
        let vis = full.visible(hidden).unwrap();
        let state = vis.state();
        assert_eq!(state.len(), 3);
        assert!(is_shown(&state, Kind::View));
        assert!(!is_shown(&state, Kind::Text));

        // Switching Look to front and syncing back updates the full arrangement
        // without dropping the hidden right column.
        let mut state = state;
        front(&mut state, Kind::Look);
        full.sync_from(&state, hidden);
        assert!(full.visible(Hidden::default()).unwrap().state().len() == 5);
        assert!(is_shown(&full.state(), Kind::Look));
    }
}
