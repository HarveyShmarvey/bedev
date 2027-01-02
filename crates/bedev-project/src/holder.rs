//! A holder, and a tool seated in one: how far the tool stands out and
//! how long the two are together are worked out from the tool's length,
//! the holder's, and how far the tool's shank is in the holder's bore.

use std::fmt;

use bedev_tool::Tool;

/// How near two lengths are taken to be the same, in millimetres.
const SAME: f64 = 1e-9;

/// A holder a project declares. Lengths are in millimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct Holder {
    pub name: String,
    pub line: usize,
    /// From the spindle's gauge line to the holder's nose face.
    pub length: f64,
    /// The diameter of the bore a shank goes into.
    pub bore_dia: f64,
    /// How far below the nose face the bore runs.
    pub bore_depth: f64,
    /// The least length of shank it must hold.
    pub grip: f64,
    /// The narrowest and the widest shank it holds.
    pub takes: (f64, f64),
    /// Its outside: how far back from the nose face, and the diameter
    /// there, going back, with straight lines between.
    pub outline: Vec<(f64, f64)>,
}

/// How a tool says it is in a holder a project declares: the holder's
/// name, and one of how far its shank is in the bore and how far it
/// stands out of the nose face.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub holder: String,
    /// The line the tool names the holder on.
    pub line: usize,
    pub seated: Option<f64>,
}

/// Why a holder is none.
#[derive(Debug, Clone, PartialEq)]
pub enum HolderFault {
    /// It has no rows, so nothing says what its outside is.
    NoOutline,
    /// A row is not two numbers, how far back and the diameter there.
    Row(String),
    /// Its first row is not at the nose face, or a row is nearer the
    /// nose face than the one above it.
    RowsGoBack,
    /// Its rows end short of the gauge line or past it.
    RowsEnd { last: f64, length: f64 },
    /// A diameter, or a length, is not more than nothing.
    NotPositive(&'static str),
    /// The narrowest shank it takes is wider than the widest.
    Takes,
    /// The bore is narrower than the widest shank it takes.
    Bore { bore_dia: f64, widest: f64 },
    /// The bore runs further than the holder is long.
    BoreDeep { bore_depth: f64, length: f64 },
    /// It must grip more than its bore is deep.
    GripDeep { grip: f64, bore_depth: f64 },
}

impl fmt::Display for HolderFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HolderFault::NoOutline => write!(
                f,
                "the holder has no rows, so nothing says what its outside is: each row is how far back from the nose face and the diameter there"
            ),
            HolderFault::Row(row) => write!(
                f,
                "`{row}` is not a row of a holder: how far back from the nose face and the diameter there"
            ),
            HolderFault::RowsGoBack => write!(
                f,
                "a holder's rows begin at its nose face, at 0, and each is as far back as the one above it or further"
            ),
            HolderFault::RowsEnd { last, length } => write!(
                f,
                "the holder's rows end {last} back from its nose face and its `length` is {length}: they end at the gauge line"
            ),
            HolderFault::NotPositive(field) => write!(f, "`{field}` is not more than nothing"),
            HolderFault::Takes => write!(
                f,
                "`takes` is the narrowest shank and then the widest, and the first is wider"
            ),
            HolderFault::Bore { bore_dia, widest } => write!(
                f,
                "`bore_dia` ({bore_dia}) is narrower than the widest shank the holder takes ({widest})"
            ),
            HolderFault::BoreDeep { bore_depth, length } => write!(
                f,
                "`bore_depth` ({bore_depth}) is more than the holder's `length` ({length})"
            ),
            HolderFault::GripDeep { grip, bore_depth } => write!(
                f,
                "`grip` ({grip}) is more than `bore_depth` ({bore_depth})"
            ),
        }
    }
}

impl Holder {
    /// Whether the holder can be one.
    pub fn check(&self) -> Result<(), HolderFault> {
        let lengths = [
            ("length", self.length),
            ("bore_dia", self.bore_dia),
            ("bore_depth", self.bore_depth),
            ("grip", self.grip),
            ("takes", self.takes.0),
            ("takes", self.takes.1),
        ];
        if let Some((field, _)) = lengths.iter().find(|(_, v)| !(v.is_finite() && *v > 0.0)) {
            return Err(HolderFault::NotPositive(field));
        }
        let Some((last, _)) = self.outline.last() else {
            return Err(HolderFault::NoOutline);
        };
        if self
            .outline
            .iter()
            .any(|(_, dia)| !(dia.is_finite() && *dia > 0.0))
        {
            return Err(HolderFault::NotPositive("a row's diameter"));
        }
        let back = |pair: &[(f64, f64)]| pair[1].0 >= pair[0].0;
        if self.outline[0].0 != 0.0 || !self.outline.windows(2).all(back) {
            return Err(HolderFault::RowsGoBack);
        }
        if (last - self.length).abs() > SAME {
            return Err(HolderFault::RowsEnd {
                last: *last,
                length: self.length,
            });
        }
        let (narrowest, widest) = self.takes;
        if narrowest > widest {
            return Err(HolderFault::Takes);
        }
        if self.bore_dia < widest - SAME {
            return Err(HolderFault::Bore {
                bore_dia: self.bore_dia,
                widest,
            });
        }
        if self.bore_depth > self.length + SAME {
            return Err(HolderFault::BoreDeep {
                bore_depth: self.bore_depth,
                length: self.length,
            });
        }
        if self.grip > self.bore_depth + SAME {
            return Err(HolderFault::GripDeep {
                grip: self.grip,
                bore_depth: self.bore_depth,
            });
        }
        Ok(())
    }
}

/// Why a tool is not in a holder as it says it is. Lengths are in
/// millimetres.
#[derive(Debug, Clone, PartialEq)]
pub enum SeatFault {
    /// It says both how far it is seated and how far it stands out, and
    /// one is worked out from the other.
    Both,
    /// It says neither.
    Neither,
    /// It states a number that is worked out from the holder, or one of a
    /// holder that is not drawn.
    Typed(&'static str),
    /// It does not state how long it is overall, which the working out
    /// starts from.
    NoLength,
    /// It stands out as far as it is long or further, so none of it is
    /// in the holder.
    NotIn { stickout: f64, overall_len: f64 },
    /// It is seated deeper than the bore goes.
    Deep { seated: f64, bore_depth: f64 },
    /// Less of its shank is in the holder than the holder must grip.
    Grip { seated: f64, grip: f64 },
    /// Its shank is not one the holder takes.
    Shank { shank_dia: f64, takes: (f64, f64) },
    /// What cuts, or its neck, reaches into the holder.
    Inside {
        what: &'static str,
        reach: f64,
        stickout: f64,
    },
}

impl fmt::Display for SeatFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SeatFault::Both => write!(
                f,
                "the tool states `seated` and `stickout`: it states one, and the other is worked out"
            ),
            SeatFault::Neither => write!(
                f,
                "the tool names a holder and states neither `seated`, how far its shank is in the holder, nor `stickout`, how far it stands out"
            ),
            SeatFault::Typed(field) => write!(
                f,
                "the tool states `{field}`, which is worked out from the holder it names"
            ),
            SeatFault::NoLength => write!(
                f,
                "the tool does not state `overall_len`, and how it sits in its holder is worked out from that"
            ),
            SeatFault::NotIn {
                stickout,
                overall_len,
            } => write!(
                f,
                "the tool stands {stickout} out of its holder and is {overall_len} long: none of it is in the holder"
            ),
            SeatFault::Deep { seated, bore_depth } => write!(
                f,
                "the tool is seated {seated} into a bore {bore_depth} deep"
            ),
            SeatFault::Grip { seated, grip } => write!(
                f,
                "the tool is seated {seated} and the holder must grip {grip}"
            ),
            SeatFault::Shank { shank_dia, takes } => write!(
                f,
                "the tool's shank is {shank_dia} across and the holder takes {} to {}",
                takes.0, takes.1
            ),
            SeatFault::Inside {
                what,
                reach,
                stickout,
            } => write!(
                f,
                "the tool's {what} {reach} from its tip and the tool stands {stickout} out: the holder would grip it there"
            ),
        }
    }
}

impl Holder {
    /// Puts a tool into the holder as `held` says: the tool then states
    /// how far it stands out, how long the two are from the tip to the
    /// gauge line, and the holder's outside, none of which it may state
    /// itself. Refused where the tool cannot be in the holder so.
    pub fn seat(&self, tool: &mut Tool, held: &Held) -> Result<(), SeatFault> {
        let typed = [
            ("gauge_len", tool.gauge_len),
            ("holder_nose_dia", tool.holder_nose_dia),
            ("holder_nose_len", tool.holder_nose_len),
            ("holder_body_dia", tool.holder_body_dia),
        ];
        if let Some((field, _)) = typed.iter().find(|(_, v)| v.is_some()) {
            return Err(SeatFault::Typed(field));
        }
        let Some(overall_len) = tool.overall_len else {
            return Err(SeatFault::NoLength);
        };
        let (seated, stickout) = match (held.seated, tool.stickout) {
            (Some(_), Some(_)) => return Err(SeatFault::Both),
            (None, None) => return Err(SeatFault::Neither),
            (Some(seated), None) => (seated, overall_len - seated),
            (None, Some(stickout)) => (overall_len - stickout, stickout),
        };
        if seated <= SAME || stickout <= SAME {
            return Err(SeatFault::NotIn {
                stickout,
                overall_len,
            });
        }
        let shank_dia = tool.shank_dia.unwrap_or(tool.dia);
        if shank_dia < self.takes.0 - SAME || shank_dia > self.takes.1 + SAME {
            return Err(SeatFault::Shank {
                shank_dia,
                takes: self.takes,
            });
        }
        if seated > self.bore_depth + SAME {
            return Err(SeatFault::Deep {
                seated,
                bore_depth: self.bore_depth,
            });
        }
        if seated < self.grip - SAME {
            return Err(SeatFault::Grip {
                seated,
                grip: self.grip,
            });
        }
        let reaches = [("neck ends", tool.neck_len), ("flutes end", tool.flute_len)];
        for (what, reach) in reaches {
            if let Some(reach) = reach.filter(|reach| *reach > stickout + SAME) {
                return Err(SeatFault::Inside {
                    what,
                    reach,
                    stickout,
                });
            }
        }
        tool.stickout = Some(stickout);
        tool.gauge_len = Some(self.length + stickout);
        tool.holder = Some(self.name.clone());
        tool.holder_outline = self.outline.clone();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Fault, Project};

    /// A block, a holder and a tool seated in it as `seat` says.
    fn text(holder: &str, seat: &str) -> String {
        format!(
            "units mm\nstock Box(w=40, l=40, h=20, x=-20, y=-20, z=0)\n\
             holder H1({holder}\n    0 28\n    10 28\n    10 40\n    30 46\n    60 46\n)\n\
             tool T1 Endmill(dia=10, overall_len=63, shank_dia=10, flute_len=20, {seat})\n\
             setup Top(offset=G54, sits=0 0 0)\n"
        )
    }

    const HOLDER: &str = "length=60, bore_dia=10.1, bore_depth=40, grip=20, takes=3 10";

    fn fault(holder: &str, seat: &str) -> Fault {
        Project::read(&text(holder, seat))
            .expect_err("refused")
            .fault
    }

    #[test]
    fn a_seated_tool_states_what_is_worked_out_and_its_holders_outside() {
        for seat in ["holder=H1, seated=28", "holder=H1, stickout=35"] {
            let project = Project::read(&text(HOLDER, seat)).expect("read");
            let tool = &project.tools[0].tool;
            assert_eq!(tool.stickout, Some(35.0), "{seat}");
            assert_eq!(tool.gauge_len, Some(95.0), "{seat}");
            assert_eq!(tool.holder.as_deref(), Some("H1"));
            assert_eq!(project.holders[0].outline.len(), 5);
            // The tool's solid is the holder's from the nose face up: as
            // drawn where it is straight, and never narrower than drawn
            // where its diameter changes.
            let solid = bedev_tool::Silhouette::of(tool);
            assert_eq!(solid.radius_at(34.0), 5.0);
            assert_eq!(solid.radius_at(35.0), 14.0);
            assert_eq!(solid.radius_at(44.9), 14.0);
            for back in [10.0, 15.5, 20.0, 29.9] {
                let drawn = 20.0 + (back - 10.0) * 0.15;
                let taken = solid.radius_at(35.0 + back);
                assert!(
                    taken >= drawn - 1e-9 && taken <= drawn + 0.15 + 1e-9,
                    "{back}"
                );
            }
            assert_eq!(solid.radius_at(70.0), 23.0);
            assert_eq!(solid.radius_at(500.0), 23.0);
        }
        // In inches the holder and the seat are inches.
        let inch = text(
            "length=2, bore_dia=0.4, bore_depth=1.5, grip=0.75, takes=0.1 0.4",
            "holder=H1, seated=1",
        )
        .replace("units mm", "units inch")
        .replace(
            "dia=10, overall_len=63, shank_dia=10, flute_len=20",
            "dia=0.375, overall_len=2.5, flute_len=0.75",
        )
        .replace("    10 28\n    10 40\n    30 46\n    60 46", "    2 28");
        let project = Project::read(&inch).expect("read");
        let tool = &project.tools[0].tool;
        assert!((tool.stickout.unwrap() - 1.5 * 25.4).abs() < 1e-9);
        assert!((tool.gauge_len.unwrap() - 3.5 * 25.4).abs() < 1e-9);
    }

    #[test]
    fn a_tool_that_cannot_be_in_its_holder_so_is_refused_with_the_numbers() {
        let seat = |seat: &str| match fault(HOLDER, seat) {
            Fault::Seat(e) => e,
            other => panic!("{seat}: {other:?}"),
        };
        assert_eq!(
            seat("holder=H1, seated=41"),
            SeatFault::Deep {
                seated: 41.0,
                bore_depth: 40.0
            }
        );
        assert_eq!(
            seat("holder=H1, seated=19"),
            SeatFault::Grip {
                seated: 19.0,
                grip: 20.0
            }
        );
        assert!(matches!(
            seat("holder=H1, stickout=22"),
            SeatFault::Deep { .. }
        ));
        assert_eq!(seat("holder=H1, seated=28, stickout=35"), SeatFault::Both);
        assert_eq!(seat("holder=H1"), SeatFault::Neither);
        assert_eq!(
            seat("holder=H1, seated=28, gauge_len=95"),
            SeatFault::Typed("gauge_len")
        );
        assert_eq!(
            seat("holder=H1, stickout=35, holder_nose_dia=28"),
            SeatFault::Typed("holder_nose_dia")
        );
        assert!(matches!(
            seat("holder=H1, stickout=63"),
            SeatFault::NotIn { .. }
        ));
        // Flutes 20 long on a tool that stands 19.5 out of a holder whose
        // bore takes it that deep.
        let deep = HOLDER.replace("bore_depth=40", "bore_depth=60");
        let inside = Project::read(&text(&deep, "holder=H1, seated=43.5")).expect_err("refused");
        assert!(matches!(
            inside.fault,
            Fault::Seat(SeatFault::Inside {
                what: "flutes end",
                ..
            })
        ));
        let narrow = HOLDER.replace("takes=3 10", "takes=3 8");
        assert!(matches!(
            fault(&narrow, "holder=H1, seated=28"),
            Fault::Seat(SeatFault::Shank { .. })
        ));
        let no_length = text(HOLDER, "holder=H1, seated=28").replace("overall_len=63, ", "");
        assert_eq!(
            Project::read(&no_length).expect_err("refused").fault,
            Fault::Seat(SeatFault::NoLength)
        );
        assert!(matches!(
            fault(HOLDER, "holder=H2, seated=28"),
            Fault::NoSuch { what: "holder", .. }
        ));
        assert_eq!(fault(HOLDER, "seated=28"), Fault::Seated);
        assert_eq!(fault(HOLDER, "holder=\"ER16\", seated=28"), Fault::Seated);
    }

    #[test]
    fn a_holder_that_is_none_is_refused_and_a_name_for_people_is_as_it_was() {
        let holder = |holder: &str| match fault(holder, "holder=H1, seated=28") {
            Fault::Holder(e) => e,
            other => panic!("{holder}: {other:?}"),
        };
        assert_eq!(
            holder(&HOLDER.replace("takes=3 10", "takes=10 3")),
            HolderFault::Takes
        );
        assert!(matches!(
            holder(&HOLDER.replace("bore_dia=10.1", "bore_dia=9")),
            HolderFault::Bore { .. }
        ));
        assert!(matches!(
            holder(&HOLDER.replace("bore_depth=40", "bore_depth=61")),
            HolderFault::BoreDeep { .. }
        ));
        assert!(matches!(
            holder(&HOLDER.replace("grip=20", "grip=41")),
            HolderFault::GripDeep { .. }
        ));
        assert!(matches!(
            holder(&HOLDER.replace("length=60", "length=70")),
            HolderFault::RowsEnd { .. }
        ));
        let rows = |from: &str, to: &str| {
            let text = text(HOLDER, "holder=H1, seated=28").replace(from, to);
            Project::read(&text).expect_err("refused").fault
        };
        assert_eq!(
            rows("    0 28\n", "    1 28\n"),
            Fault::Holder(HolderFault::RowsGoBack)
        );
        assert_eq!(
            rows("    30 46\n", "    5 46\n"),
            Fault::Holder(HolderFault::RowsGoBack)
        );
        assert!(matches!(
            rows("    30 46\n", "    30 46 1\n"),
            Fault::Holder(HolderFault::Row(_))
        ));
        assert_eq!(
            rows("    0 28\n    10 28\n    10 40\n    30 46\n    60 46\n", ""),
            Fault::Holder(HolderFault::NoOutline)
        );
        // A holder named between quotes is a name and nothing more.
        let named = text(HOLDER, "holder=\"ER16\", stickout=35");
        let project = Project::read(&named).expect("read");
        let tool = &project.tools[0];
        assert_eq!((tool.held.as_ref(), tool.tool.gauge_len), (None, None));
        assert!(tool.tool.holder_outline.is_empty());
    }
}
