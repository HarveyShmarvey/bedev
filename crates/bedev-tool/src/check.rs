//! Whether a declared tool is one possible tool.

use crate::silhouette::profile_max_radius_from;
use crate::tool::{Chamfer, Kind, Rounder, Tool};
use bedev_math::Portable as _;
use std::fmt;

/// Why a declared tool is not a possible tool. Fields are named as the
/// declaration names them. Lengths are millimetres, angles degrees.
#[derive(Clone, Debug, PartialEq)]
pub enum ToolError {
    /// A number is infinite or not a number.
    NotFinite { field: &'static str },
    /// A number that must be above zero is not.
    NotPositive { field: &'static str, value: f64 },
    /// A number that must not be below zero is.
    Negative { field: &'static str, value: f64 },
    /// `needed_by` is declared, or is the tool's kind, and cannot be placed
    /// or understood without `field`, which is absent.
    Needs {
        field: &'static str,
        needed_by: &'static str,
    },
    /// `field` is declared on a tool where `with` already says the same
    /// thing, or where nothing would read it.
    Conflicts {
        field: &'static str,
        with: &'static str,
    },
    /// A measured error as large as the nominal value it corrects.
    ErrorSwallowsNominal {
        field: &'static str,
        error: f64,
        nominal: f64,
    },
    /// A trail-off outside [0, 90).
    TrailOutOfRange { field: &'static str, value: f64 },
    /// The two trail-offs leave nothing of the quarter round between them.
    NoArcLeft { trail_wall: f64, trail_face: f64 },
    /// The pilot is not under the cylinder the arc is tangent to, so it
    /// would rub the finished wall.
    PilotNotRelieved { pilot: f64, effective_dia: f64 },
    /// The arc's centre is at or beyond the tip, leaving no pilot.
    ArcCentreUnderTip { gauge_z: f64, arc_radius: f64 },
    /// The body is narrower than a diameter of its own ground form.
    BodyNarrowerThanForm {
        dia: f64,
        field: &'static str,
        value: f64,
    },
    /// An included angle, nominal or actual, outside (0, 180).
    AngleOutOfRange { angle: f64 },
    /// The gauge point is not on the cone above the tip flat.
    TipNotBelowGauge { tip_dia: f64, gauge_dia: f64 },
    /// The cone through the gauge point is already wider than the tip flat
    /// at the tip: the gauge point, the angle and the flat cannot all be
    /// true of one tool.
    ConeBelowTip { width_at_tip: f64, tip_dia: f64 },
    /// The gauge line is nearer the tip than where the tool leaves its
    /// holder.
    GaugeShorterThanStickout { gauge_len: f64, stickout: f64 },
    /// The flutes end inside the ball.
    FlutesEndInsideBall { flute_len: f64, ball_radius: f64 },
    /// The flutes, the flutes and neck together, or a ground form's cut
    /// run past the stickout.
    PastStickout {
        what: &'static str,
        reach: f64,
        stickout: f64,
    },
    /// A shank narrower than the body of a ground tool. Where the body
    /// would step down to it is not declared.
    ShankNarrowerThanBody { shank_dia: f64, dia: f64 },
    /// A shank narrower than the outline drawn above the top of the cut.
    ShankNarrowerThanRelief { shank_dia: f64, relief_dia: f64 },
    /// A neck that is not narrower than the cutting diameter.
    NeckNotRelieved { neck_dia: f64, dia: f64 },
    /// The holder's nose is wider than its body.
    NoseWiderThanBody { nose_dia: f64, body_dia: f64 },
    /// The holder's nose is narrower than the shank it grips.
    NoseNarrowerThanShank { nose_dia: f64, gripped_dia: f64 },
    /// The top of the cut is above the outline's top point.
    CutAboveProfile { cut_top: f64, drawn_top: f64 },
    /// The bottom of the cut is at or above its top.
    EmptyCut { bottom: f64, top: f64 },
    /// A drill's point is longer than its flutes.
    PointPastFlutes { point_len: f64, flute_len: f64 },
    /// The hole a tap goes into is as wide as the tap or wider, so no
    /// thread would be cut.
    HoleNotUnderTap { hole_dia: f64, dia: f64 },
    /// An end mill's corner is as wide as half its diameter or wider, so
    /// no flat is left at its end.
    NoFlatLeft { corner_radius: f64, dia: f64 },
    /// The flutes end inside the round of the corner.
    FlutesEndInsideCorner { flute_len: f64, corner_radius: f64 },
    /// A drawn outline with no points.
    ProfileEmpty,
    /// A drawn outline whose points are not in order of height.
    ProfileNotSorted,
    /// A drawn outline that is nowhere off the tool axis.
    ProfileHasNoWidth,
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ToolError::*;
        match self {
            NotFinite { field } => write!(f, "{field} is not a finite number"),
            NotPositive { field, value } => write!(f, "{field} ({value}) must be positive"),
            Negative { field, value } => write!(f, "{field} ({value}) must not be negative"),
            Needs { field, needed_by } => write!(f, "{needed_by} needs {field}"),
            Conflicts { field, with } => write!(
                f,
                "{field} cannot be declared with {with}, which already says what it would"
            ),
            ErrorSwallowsNominal {
                field,
                error,
                nominal,
            } => write!(
                f,
                "{field} ({error}) is as large as the nominal value ({nominal}) it corrects"
            ),
            TrailOutOfRange { field, value } => write!(
                f,
                "{field} ({value}deg) must be at least 0 and under 90: it is how far the arc falls short of tangency"
            ),
            NoArcLeft {
                trail_wall,
                trail_face,
            } => write!(
                f,
                "trail_wall ({trail_wall}deg) and trail_face ({trail_face}deg) leave no arc between them: a quarter round is 90deg"
            ),
            PilotNotRelieved {
                pilot,
                effective_dia,
            } => write!(
                f,
                "pilot ({pilot}) is not under effective_dia ({effective_dia}): the pilot must be relieved or it rubs the finished wall"
            ),
            ArcCentreUnderTip {
                gauge_z,
                arc_radius,
            } => write!(
                f,
                "gauge_z ({gauge_z}) is not above the arc radius ({arc_radius}): the arc's centre would be at or beyond the tip"
            ),
            BodyNarrowerThanForm { dia, field, value } => write!(
                f,
                "dia ({dia}) is the body's diameter and is smaller than {field} ({value})"
            ),
            AngleOutOfRange { angle } => write!(
                f,
                "the included angle ({angle}deg) must be above 0 and under 180"
            ),
            TipNotBelowGauge { tip_dia, gauge_dia } => write!(
                f,
                "tip_dia ({tip_dia}) is not under gauge_dia ({gauge_dia}): the gauge point must be on the cone above the tip flat"
            ),
            ConeBelowTip {
                width_at_tip,
                tip_dia,
            } => write!(
                f,
                "the cone is already {width_at_tip} wide at the tip, wider than tip_dia ({tip_dia}): the gauge point, the angle and the tip flat cannot all be true of one tool"
            ),
            GaugeShorterThanStickout {
                gauge_len,
                stickout,
            } => write!(
                f,
                "gauge_len ({gauge_len}) is shorter than stickout ({stickout})"
            ),
            FlutesEndInsideBall {
                flute_len,
                ball_radius,
            } => write!(
                f,
                "flute_len ({flute_len}) is shorter than the ball radius ({ball_radius}): the flutes cannot end inside the ball"
            ),
            PastStickout {
                what,
                reach,
                stickout,
            } => write!(f, "{what} ({reach}) runs past stickout ({stickout})"),
            ShankNarrowerThanBody { shank_dia, dia } => write!(
                f,
                "shank_dia ({shank_dia}) is narrower than the body, dia ({dia}), and where the body would step down to it is not declared"
            ),
            ShankNarrowerThanRelief {
                shank_dia,
                relief_dia,
            } => write!(
                f,
                "shank_dia ({shank_dia}) is narrower than the outline drawn above cut_top ({relief_dia} at its widest)"
            ),
            NeckNotRelieved { neck_dia, dia } => write!(
                f,
                "neck_dia ({neck_dia}) is not narrower than the cutting diameter ({dia})"
            ),
            NoseWiderThanBody { nose_dia, body_dia } => write!(
                f,
                "holder_nose_dia ({nose_dia}) is wider than holder_body_dia ({body_dia})"
            ),
            NoseNarrowerThanShank {
                nose_dia,
                gripped_dia,
            } => write!(
                f,
                "holder_nose_dia ({nose_dia}) is narrower than the shank it grips ({gripped_dia})"
            ),
            CutAboveProfile { cut_top, drawn_top } => write!(
                f,
                "cut_top ({cut_top}) is above the outline's top point ({drawn_top})"
            ),
            EmptyCut { bottom, top } => write!(
                f,
                "cut_bottom ({bottom}) is at or above the top of the cut ({top})"
            ),
            PointPastFlutes {
                point_len,
                flute_len,
            } => write!(
                f,
                "the point is {point_len} long, longer than flute_len ({flute_len})"
            ),
            NoFlatLeft { corner_radius, dia } => write!(
                f,
                "corner_radius ({corner_radius}) is not under half of dia ({dia}), which leaves no flat at the end: a cutter that is round all the way is a Ballmill"
            ),
            FlutesEndInsideCorner {
                flute_len,
                corner_radius,
            } => write!(
                f,
                "flute_len ({flute_len}) is shorter than corner_radius ({corner_radius}): the flutes cannot end inside the corner"
            ),
            HoleNotUnderTap { hole_dia, dia } => write!(
                f,
                "hole_dia ({hole_dia}) is not under dia ({dia}): a tap cuts its thread into the walls of a hole narrower than itself"
            ),
            ProfileEmpty => write!(f, "the drawn outline has no points"),
            ProfileNotSorted => write!(f, "the drawn outline's points are not in order of height"),
            ProfileHasNoWidth => write!(f, "the drawn outline is nowhere off the tool axis"),
        }
    }
}

impl std::error::Error for ToolError {}

/// A neck: its diameter and its length, all or none.
const NECK: [&str; 2] = ["neck_dia", "neck_len"];

/// A holder's numbers.
const HOLDER: [&str; 3] = ["holder_nose_dia", "holder_nose_len", "holder_body_dia"];

/// The nose's length says where the holder's body starts, and the body
/// needs that bottom: all or none.
const HOLDER_BODY: [&str; 2] = ["holder_nose_len", "holder_body_dia"];

/// A field a tool has only beside another, and the fields any one of
/// which needs it.
type NeededBy = (&'static str, &'static [&'static str]);

/// A drill's point comes with the flutes that carry away what it cuts.
const POINTED: NeededBy = ("flute_len", &["point"]);

/// On a rod only the flute length gives the shank a bottom.
const SHANKED: NeededBy = ("flute_len", &["shank_dia"]);

/// The neck starts where the flutes end.
const NECKED: NeededBy = ("flute_len", &NECK);

/// The holder's nose face is at the stickout plane.
const HELD: NeededBy = ("stickout", &HOLDER);

/// A holder's body sits on its nose.
const NOSED: NeededBy = ("holder_nose_dia", &HOLDER_BODY);

impl Kind {
    /// The groups of fields a tool of this kind has all of or none of,
    /// as the declaration names them.
    pub fn together(self) -> &'static [&'static [&'static str]] {
        if self.ground() {
            &[&HOLDER_BODY]
        } else {
            &[&NECK, &HOLDER_BODY]
        }
    }

    /// The fields a tool of this kind with no drawn outline has only
    /// beside another, as the declaration names them: each field, and
    /// the fields any one of which needs it. A tool that declares one of
    /// those and not the field is refused as needing it.
    pub fn needed_by(self) -> &'static [(&'static str, &'static [&'static str])] {
        match self {
            Kind::Drill => &[POINTED, SHANKED, NECKED, HELD, NOSED],
            _ if self.ground() => &[HELD, NOSED],
            _ => &[SHANKED, NECKED, HELD, NOSED],
        }
    }

    /// Whether a tool of this kind cuts with a form ground into it,
    /// which says where it narrows and where it stops cutting.
    fn ground(self) -> bool {
        matches!(self, Kind::CornerRounder | Kind::ChamferMill)
    }
}

fn positive(field: &'static str, value: f64) -> Result<(), ToolError> {
    if value > 0.0 {
        Ok(())
    } else {
        Err(ToolError::NotPositive { field, value })
    }
}

impl Tool {
    /// Whether the declared numbers describe one possible tool. Every check
    /// is a claim about the tool alone, true or false with no cut in sight.
    pub fn check(&self) -> Result<(), ToolError> {
        self.check_finite()?;
        positive("dia", self.dia)?;
        self.check_records()?;
        if let Some(rd) = &self.rounder {
            check_rounder(rd, self.dia)?;
        }
        if let Some(ch) = &self.chamfer {
            check_chamfer(ch, self.dia)?;
        }
        self.check_body()?;
        self.check_point()?;
        self.check_thread()?;
        self.check_corner()?;
        self.check_cut()
    }

    /// Whether the field so named, of those a tool has only beside
    /// another, is declared.
    fn declares(&self, field: &str) -> bool {
        match field {
            "point" => self.point.is_some(),
            "pitch" => self.pitch.is_some(),
            "hole_dia" => self.hole_dia.is_some(),
            "flute_len" => self.flute_len.is_some(),
            "shank_dia" => self.shank_dia.is_some(),
            "neck_dia" => self.neck_dia.is_some(),
            "neck_len" => self.neck_len.is_some(),
            "stickout" => self.stickout.is_some(),
            "holder_nose_dia" => self.holder_nose_dia.is_some(),
            "holder_nose_len" => self.holder_nose_len.is_some(),
            "holder_body_dia" => self.holder_body_dia.is_some(),
            _ => false,
        }
    }

    /// Refused as needing the first of these fields it lacks where it
    /// declares some of them and not all.
    fn check_together(&self, fields: &[&'static str]) -> Result<(), ToolError> {
        let declared = fields.iter().find(|field| self.declares(field));
        let lacked = fields.iter().find(|field| !self.declares(field));
        match (declared, lacked) {
            (Some(&needed_by), Some(&field)) => Err(ToolError::Needs { field, needed_by }),
            _ => Ok(()),
        }
    }

    /// Refused as needing the field where it declares one of the fields
    /// that needs it and not the field.
    fn check_needed(&self, (field, by): NeededBy) -> Result<(), ToolError> {
        match by.iter().find(|said| self.declares(said)) {
            Some(&needed_by) if !self.declares(field) => Err(ToolError::Needs { field, needed_by }),
            _ => Ok(()),
        }
    }

    /// A drill's point: an angle only a drill has, with the flutes that
    /// carry away what it cuts.
    fn check_point(&self) -> Result<(), ToolError> {
        let Some(angle) = self.point else {
            return Ok(());
        };
        if self.kind != Kind::Drill {
            return Err(ToolError::Conflicts {
                field: "point",
                with: self.kind.name(),
            });
        }
        if !(angle > 0.0 && angle < 180.0) {
            return Err(ToolError::AngleOutOfRange { angle });
        }
        self.check_needed(POINTED)?;
        match (self.point_len(), self.flute_len) {
            (Some(point_len), Some(flute_len)) if point_len > flute_len => {
                Err(ToolError::PointPastFlutes {
                    point_len,
                    flute_len,
                })
            }
            _ => Ok(()),
        }
    }

    /// A tap's thread: a pitch and the hole the tap goes into, which
    /// only a tap has, and has both of.
    fn check_thread(&self) -> Result<(), ToolError> {
        let said = [("pitch", self.pitch), ("hole_dia", self.hole_dia)];
        if self.kind != Kind::Tap {
            return match said.iter().find(|(_, v)| v.is_some()) {
                Some(&(field, _)) => Err(ToolError::Conflicts {
                    field,
                    with: self.kind.name(),
                }),
                None => Ok(()),
            };
        }
        for (field, value) in said {
            match value {
                Some(value) => positive(field, value)?,
                None => {
                    return Err(ToolError::Needs {
                        field,
                        needed_by: "Tap",
                    })
                }
            }
        }
        match self.hole_dia {
            Some(hole_dia) if hole_dia >= self.dia => Err(ToolError::HoleNotUnderTap {
                hole_dia,
                dia: self.dia,
            }),
            _ => Ok(()),
        }
    }

    /// An end mill's round corner: a flat is left inside it, and the
    /// flutes go past it.
    fn check_corner(&self) -> Result<(), ToolError> {
        let Some(corner_radius) = self.corner_radius else {
            return Ok(());
        };
        let field = "corner_radius";
        if self.kind != Kind::Endmill {
            let with = self.kind.name();
            return Err(ToolError::Conflicts { field, with });
        }
        if self.profile.is_some() {
            let with = "profile";
            return Err(ToolError::Conflicts { field, with });
        }
        positive(field, corner_radius)?;
        if 2.0 * corner_radius >= self.dia {
            let dia = self.dia;
            return Err(ToolError::NoFlatLeft { corner_radius, dia });
        }
        match self.flute_len {
            Some(flute_len) if flute_len < corner_radius => Err(ToolError::FlutesEndInsideCorner {
                flute_len,
                corner_radius,
            }),
            _ => Ok(()),
        }
    }

    /// Every declared number is finite.
    fn check_finite(&self) -> Result<(), ToolError> {
        let mut numbers = vec![
            ("dia", Some(self.dia)),
            ("point", self.point),
            ("pitch", self.pitch),
            ("hole_dia", self.hole_dia),
            ("corner_radius", self.corner_radius),
            ("flute_len", self.flute_len),
            ("shank_dia", self.shank_dia),
            ("neck_dia", self.neck_dia),
            ("neck_len", self.neck_len),
            ("stickout", self.stickout),
            ("gauge_len", self.gauge_len),
            ("overall_len", self.overall_len),
            ("holder_nose_dia", self.holder_nose_dia),
            ("holder_nose_len", self.holder_nose_len),
            ("holder_body_dia", self.holder_body_dia),
            ("cut_bottom", self.cut_bottom),
            ("cut_top", self.cut_top),
        ];
        if let Some(rd) = &self.rounder {
            numbers.extend([
                ("radius", Some(rd.radius)),
                ("effective_dia", Some(rd.effective_dia)),
                ("gauge_z", Some(rd.gauge_z)),
                ("pilot", Some(rd.pilot)),
                ("radius_error", Some(rd.radius_error)),
                ("trail_wall", Some(rd.trail_wall)),
                ("trail_face", Some(rd.trail_face)),
            ]);
        }
        if let Some(ch) = &self.chamfer {
            numbers.extend([
                ("angle", Some(ch.angle)),
                ("angle_error", Some(ch.angle_error)),
                ("gauge_dia", Some(ch.gauge_dia)),
                ("gauge_z", Some(ch.gauge_z)),
                ("tip_dia", Some(ch.tip_dia)),
            ]);
        }
        for p in self.profile.iter().flatten() {
            numbers.extend([("profile", Some(p.r)), ("profile", Some(p.h))]);
        }
        match numbers
            .iter()
            .find(|(_, v)| v.is_some_and(|v| !v.is_finite()))
        {
            Some(&(field, _)) => Err(ToolError::NotFinite { field }),
            None => Ok(()),
        }
    }

    /// The kind and the records agree, and a drawn outline is well formed.
    fn check_records(&self) -> Result<(), ToolError> {
        let kind = self.kind.name();
        for (field, present, wanted_by) in [
            ("rounder", self.rounder.is_some(), Kind::CornerRounder),
            ("chamfer", self.chamfer.is_some(), Kind::ChamferMill),
        ] {
            match (present, self.kind == wanted_by) {
                (false, true) => {
                    return Err(ToolError::Needs {
                        field,
                        needed_by: kind,
                    })
                }
                (true, false) => return Err(ToolError::Conflicts { field, with: kind }),
                _ => {}
            }
        }
        let Some(pts) = &self.profile else {
            return Ok(());
        };
        if self.ground() {
            return Err(ToolError::Conflicts {
                field: "profile",
                with: kind,
            });
        }
        if pts.is_empty() {
            return Err(ToolError::ProfileEmpty);
        }
        if let Some(p) = pts.iter().find(|p| p.r < 0.0) {
            return Err(ToolError::Negative {
                field: "profile",
                value: p.r,
            });
        }
        if pts.windows(2).any(|w| w[1].h < w[0].h) {
            return Err(ToolError::ProfileNotSorted);
        }
        if pts.iter().all(|p| p.r < 1e-9) {
            return Err(ToolError::ProfileHasNoWidth);
        }
        Ok(())
    }

    /// Whether the tool's form is ground and derived, not drawn or a rod.
    fn ground(&self) -> bool {
        self.rounder.is_some() || self.chamfer.is_some()
    }

    /// The height at which a ground form stops cutting. `None` for a tool
    /// that is not ground.
    fn ground_top(&self) -> Option<f64> {
        self.ground_arc()
            .map(|arc| arc.cutting_top())
            .or_else(|| self.ground_cone().map(|cone| cone.flank_top()))
    }

    /// The name of what already owns the tool's outline, when something
    /// does: a rod's body fields have nothing to say there.
    fn outline_owner(&self) -> Option<&'static str> {
        if self.profile.is_some() {
            Some("profile")
        } else if self.ground() {
            Some(self.kind.name())
        } else {
            None
        }
    }

    /// The flutes, shank, neck, stickout and holder.
    fn check_body(&self) -> Result<(), ToolError> {
        for (field, v) in [
            ("flute_len", self.flute_len),
            ("shank_dia", self.shank_dia),
            ("neck_dia", self.neck_dia),
            ("neck_len", self.neck_len),
            ("stickout", self.stickout),
            ("gauge_len", self.gauge_len),
            ("overall_len", self.overall_len),
            ("holder_nose_dia", self.holder_nose_dia),
            ("holder_nose_len", self.holder_nose_len),
            ("holder_body_dia", self.holder_body_dia),
        ] {
            if let Some(v) = v {
                positive(field, v)?;
            }
        }
        if self.flute_count == Some(0) {
            return Err(ToolError::NotPositive {
                field: "flute_count",
                value: 0.0,
            });
        }
        if self.holder.as_deref().is_some_and(|s| s.trim().is_empty()) {
            return Err(ToolError::Needs {
                field: "a name",
                needed_by: "holder",
            });
        }
        // The gauge line is at the spindle, beyond where the tool leaves
        // its holder.
        if let (Some(gauge_len), Some(stickout)) = (self.gauge_len, self.stickout) {
            if gauge_len < stickout {
                return Err(ToolError::GaugeShorterThanStickout {
                    gauge_len,
                    stickout,
                });
            }
        }
        // A disc on a neck is its diameter, its thickness, and the neck's
        // diameter and length.
        if self.kind == Kind::TSlotCutter {
            for (field, v) in [
                ("flute_len", self.flute_len),
                ("neck_dia", self.neck_dia),
                ("neck_len", self.neck_len),
            ] {
                if v.is_none() {
                    return Err(ToolError::Needs {
                        field,
                        needed_by: "TSlotCutter",
                    });
                }
            }
        }
        if let Some(fl) = self.flute_len {
            // A drawn outline's top point, or a ground form's run-out,
            // already says where cutting stops.
            if let Some(with) = self.outline_owner() {
                return Err(ToolError::Conflicts {
                    field: "flute_len",
                    with,
                });
            }
            if self.kind == Kind::Ballmill && fl < self.dia / 2.0 {
                return Err(ToolError::FlutesEndInsideBall {
                    flute_len: fl,
                    ball_radius: self.dia / 2.0,
                });
            }
            if let Some(stickout) = self.stickout {
                if fl > stickout {
                    return Err(ToolError::PastStickout {
                        what: "flute_len",
                        reach: fl,
                        stickout,
                    });
                }
            }
        }
        // A ground form cuts up to where its arc or flank runs out, and
        // the holder starts above that.
        if let (Some(stickout), Some(reach)) = (self.stickout, self.ground_top()) {
            if reach > stickout + 1e-9 {
                return Err(ToolError::PastStickout {
                    what: "the top of the cut",
                    reach,
                    stickout,
                });
            }
        }
        if let Some(shank_dia) = self.shank_dia {
            if self.ground() {
                // A wider shank is a fact the solid can hold. A narrower
                // one needs the shoulder's length to say where the step
                // down is, and nothing declares that.
                if shank_dia < self.dia {
                    return Err(ToolError::ShankNarrowerThanBody {
                        shank_dia,
                        dia: self.dia,
                    });
                }
            } else if self.profile.is_none() {
                self.check_needed(SHANKED)?;
            }
        }
        self.check_neck()?;
        self.check_holder()
    }

    fn check_neck(&self) -> Result<(), ToolError> {
        self.check_together(&NECK)?;
        let (Some(neck_dia), Some(neck_len)) = (self.neck_dia, self.neck_len) else {
            return Ok(());
        };
        // A drawn or ground tool's outline already says where it narrows.
        if let Some(with) = self.outline_owner() {
            return Err(ToolError::Conflicts {
                field: "neck_dia",
                with,
            });
        }
        self.check_needed(NECKED)?;
        let Some(flute_len) = self.flute_len else {
            return Ok(());
        };
        // Relieved means ground back from the cutting diameter. A neck is
        // not held narrower than the shank: a reduced shank is odd, not
        // impossible.
        if neck_dia >= self.dia {
            return Err(ToolError::NeckNotRelieved {
                neck_dia,
                dia: self.dia,
            });
        }
        if let Some(stickout) = self.stickout {
            // A neck that ends exactly at the nose face is the shortest
            // stickout the tool allows, and is accepted.
            if flute_len + neck_len > stickout + 1e-9 {
                return Err(ToolError::PastStickout {
                    what: "flute_len plus neck_len",
                    reach: flute_len + neck_len,
                    stickout,
                });
            }
        }
        Ok(())
    }

    /// The holder's numbers. Its name is free to stand alone.
    fn check_holder(&self) -> Result<(), ToolError> {
        let Some(&first) = HOLDER.iter().find(|field| self.declares(field)) else {
            return Ok(());
        };
        // A rod and a ground tool have a holder over their shank. A drawn
        // outline goes on up at its shank, and nothing would read one.
        if self.profile.is_some() {
            return Err(ToolError::Conflicts {
                field: first,
                with: "profile",
            });
        }
        self.check_needed(HELD)?;
        self.check_needed(NOSED)?;
        self.check_together(&HOLDER_BODY)?;
        let Some(nose_dia) = self.holder_nose_dia else {
            return Ok(());
        };
        if let Some(body_dia) = self.holder_body_dia {
            if nose_dia > body_dia {
                return Err(ToolError::NoseWiderThanBody { nose_dia, body_dia });
            }
        }
        // The shank runs into the holder, so a nose narrower than what it
        // grips would understate the solid there.
        let gripped_dia = self.shank_dia.unwrap_or(self.dia);
        if nose_dia < gripped_dia {
            return Err(ToolError::NoseNarrowerThanShank {
                nose_dia,
                gripped_dia,
            });
        }
        Ok(())
    }

    /// The bottom and top of a drawn outline's cut.
    fn check_cut(&self) -> Result<(), ToolError> {
        let Some(field) = self
            .cut_bottom
            .map(|_| "cut_bottom")
            .or(self.cut_top.map(|_| "cut_top"))
        else {
            return Ok(());
        };
        let Some(pts) = &self.profile else {
            // A rod's flute length, or a ground form's run-out, already
            // says where cutting stops.
            return Err(match self.outline_owner() {
                Some(with) => ToolError::Conflicts { field, with },
                None => ToolError::Needs {
                    field: "profile",
                    needed_by: field,
                },
            });
        };
        let drawn_top = pts[pts.len() - 1].h;
        if let Some(cut_top) = self.cut_top {
            positive("cut_top", cut_top)?;
            if cut_top > drawn_top + 1e-9 {
                return Err(ToolError::CutAboveProfile { cut_top, drawn_top });
            }
        }
        let bottom = self.cut_bottom.unwrap_or(0.0);
        if bottom < 0.0 {
            return Err(ToolError::Negative {
                field: "cut_bottom",
                value: bottom,
            });
        }
        let top = self.cut_top.unwrap_or(drawn_top);
        if bottom >= top - 1e-9 {
            return Err(ToolError::EmptyCut { bottom, top });
        }
        // Everything drawn above the top of the cut is relieved body. A
        // shank narrower than that relief would erase drawn steel.
        if let (Some(cut_top), Some(shank_dia)) = (self.cut_top, self.shank_dia) {
            let relief_max = profile_max_radius_from(pts, cut_top);
            if shank_dia / 2.0 < relief_max - 1e-9 {
                return Err(ToolError::ShankNarrowerThanRelief {
                    shank_dia,
                    relief_dia: 2.0 * relief_max,
                });
            }
        }
        Ok(())
    }
}

fn check_rounder(rd: &Rounder, dia: f64) -> Result<(), ToolError> {
    positive("radius", rd.radius)?;
    positive("effective_dia", rd.effective_dia)?;
    positive("pilot", rd.pilot)?;
    if rd.radius_error.abs() >= rd.radius {
        return Err(ToolError::ErrorSwallowsNominal {
            field: "radius_error",
            error: rd.radius_error,
            nominal: rd.radius,
        });
    }
    for (field, value) in [("trail_wall", rd.trail_wall), ("trail_face", rd.trail_face)] {
        if !(0.0..90.0).contains(&value) {
            return Err(ToolError::TrailOutOfRange { field, value });
        }
    }
    if rd.trail_wall + rd.trail_face >= 90.0 {
        return Err(ToolError::NoArcLeft {
            trail_wall: rd.trail_wall,
            trail_face: rd.trail_face,
        });
    }
    // On a catalogue drawing the pilot and the tangent cylinder are equal.
    // A ground pilot is under it; one that is not is rubbing the wall, or
    // the two numbers were swapped.
    if rd.pilot >= rd.effective_dia {
        return Err(ToolError::PilotNotRelieved {
            pilot: rd.pilot,
            effective_dia: rd.effective_dia,
        });
    }
    // The arc's centre is at `gauge_z - R` and has to clear the tip.
    let arc_radius = rd.arc_radius();
    if rd.gauge_z <= arc_radius {
        return Err(ToolError::ArcCentreUnderTip {
            gauge_z: rd.gauge_z,
            arc_radius,
        });
    }
    if dia < rd.effective_dia {
        return Err(ToolError::BodyNarrowerThanForm {
            dia,
            field: "effective_dia",
            value: rd.effective_dia,
        });
    }
    Ok(())
}

fn check_chamfer(ch: &Chamfer, dia: f64) -> Result<(), ToolError> {
    let in_range = |angle: f64| 0.0 < angle && angle < 180.0;
    if !in_range(ch.angle) {
        return Err(ToolError::AngleOutOfRange { angle: ch.angle });
    }
    if ch.angle_error.abs() >= ch.angle {
        return Err(ToolError::ErrorSwallowsNominal {
            field: "angle_error",
            error: ch.angle_error,
            nominal: ch.angle,
        });
    }
    let actual = ch.actual_angle();
    if !in_range(actual) {
        return Err(ToolError::AngleOutOfRange { angle: actual });
    }
    positive("gauge_dia", ch.gauge_dia)?;
    positive("gauge_z", ch.gauge_z)?;
    // Every ground cone has a flat at its tip. Zero would declare the
    // catalogue's sharp point.
    positive("tip_dia", ch.tip_dia)?;
    if ch.tip_dia >= ch.gauge_dia {
        return Err(ToolError::TipNotBelowGauge {
            tip_dia: ch.tip_dia,
            gauge_dia: ch.gauge_dia,
        });
    }
    if dia < ch.gauge_dia {
        return Err(ToolError::BodyNarrowerThanForm {
            dia,
            field: "gauge_dia",
            value: ch.gauge_dia,
        });
    }
    // The cone through the gauge point must reach the flat's radius at or
    // above the tip. The tolerance is for float noise on an exact fit.
    let slope = ch.phi_half().ptan();
    let h_apex = ch.gauge_z - (ch.gauge_dia / 2.0) / slope;
    if h_apex + (ch.tip_dia / 2.0) / slope < -1e-9 {
        return Err(ToolError::ConeBelowTip {
            width_at_tip: 2.0 * (-h_apex) * slope,
            tip_dia: ch.tip_dia,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool::tests::{chamfer_mill, rounder};
    use crate::tool::Pt;

    fn endmill() -> Tool {
        Tool::new(Kind::Endmill, 10.0)
    }

    fn drawn() -> Tool {
        let pts = [(0.0, 0.0), (6.0, 6.0), (4.0, 10.0)];
        Tool {
            profile: Some(pts.iter().map(|&(r, h)| Pt { r, h }).collect()),
            ..Tool::new(Kind::FormTool, 12.0)
        }
    }

    /// The error from a tool changed in one way.
    fn refused(mut tool: Tool, change: impl FnOnce(&mut Tool)) -> ToolError {
        assert_eq!(
            tool.check(),
            Ok(()),
            "the tool must be good before the change"
        );
        change(&mut tool);
        tool.check().expect_err("the change must be refused")
    }

    fn needs(field: &'static str, needed_by: &'static str) -> ToolError {
        ToolError::Needs { field, needed_by }
    }

    fn conflicts(field: &'static str, with: &'static str) -> ToolError {
        ToolError::Conflicts { field, with }
    }

    #[test]
    fn a_round_corner_is_an_end_mills_and_leaves_a_flat_inside_it() {
        let cornered = || Tool {
            corner_radius: Some(1.0),
            flute_len: Some(20.0),
            ..endmill()
        };
        assert_eq!(cornered().check(), Ok(()));
        assert_eq!(
            refused(cornered(), |t| t.kind = Kind::Ballmill),
            conflicts("corner_radius", "Ballmill")
        );
        assert_eq!(
            refused(cornered(), |t| {
                t.flute_len = None;
                t.profile = drawn().profile;
            }),
            conflicts("corner_radius", "profile")
        );
        for value in [0.0, -1.0] {
            assert_eq!(
                refused(cornered(), |t| t.corner_radius = Some(value)),
                ToolError::NotPositive {
                    field: "corner_radius",
                    value
                }
            );
        }
        for corner_radius in [5.0, 6.0] {
            assert_eq!(
                refused(cornered(), |t| t.corner_radius = Some(corner_radius)),
                ToolError::NoFlatLeft {
                    corner_radius,
                    dia: 10.0
                }
            );
        }
        assert_eq!(
            refused(cornered(), |t| t.corner_radius = Some(f64::INFINITY)),
            ToolError::NotFinite {
                field: "corner_radius"
            }
        );
        assert_eq!(
            refused(cornered(), |t| t.flute_len = Some(0.5)),
            ToolError::FlutesEndInsideCorner {
                flute_len: 0.5,
                corner_radius: 1.0
            }
        );
    }

    #[test]
    fn a_point_is_a_drills_and_comes_with_flutes_longer_than_itself() {
        let drill = || Tool {
            point: Some(118.0),
            flute_len: Some(30.0),
            ..Tool::new(Kind::Drill, 6.0)
        };
        assert_eq!(drill().check(), Ok(()));
        assert_eq!(
            refused(drill(), |t| t.kind = Kind::Endmill),
            conflicts("point", "Endmill")
        );
        for angle in [0.0, -30.0, 180.0, 200.0] {
            assert_eq!(
                refused(drill(), |t| t.point = Some(angle)),
                ToolError::AngleOutOfRange { angle }
            );
        }
        assert_eq!(
            refused(drill(), |t| t.point = Some(f64::NAN)),
            ToolError::NotFinite { field: "point" }
        );
        assert_eq!(
            refused(drill(), |t| t.flute_len = None),
            needs("flute_len", "point")
        );
        let point_len = drill().point_len().unwrap();
        assert_eq!(
            refused(drill(), |t| t.flute_len = Some(1.0)),
            ToolError::PointPastFlutes {
                point_len,
                flute_len: 1.0
            }
        );
        // A drill that states no point is still a tool: it is one no run
        // drills with.
        assert_eq!(Tool::new(Kind::Drill, 6.0).check(), Ok(()));
    }

    #[test]
    fn a_number_must_be_finite_and_a_size_positive() {
        assert_eq!(
            refused(endmill(), |t| t.dia = f64::NAN),
            ToolError::NotFinite { field: "dia" }
        );
        assert_eq!(
            refused(endmill(), |t| t.stickout = Some(f64::INFINITY)),
            ToolError::NotFinite { field: "stickout" }
        );
        assert_eq!(
            refused(endmill(), |t| t.dia = 0.0),
            ToolError::NotPositive {
                field: "dia",
                value: 0.0
            }
        );
        assert_eq!(
            refused(endmill(), |t| t.flute_len = Some(-2.0)),
            ToolError::NotPositive {
                field: "flute_len",
                value: -2.0
            }
        );
        assert_eq!(
            refused(endmill(), |t| t.flute_count = Some(0)),
            ToolError::NotPositive {
                field: "flute_count",
                value: 0.0
            }
        );
    }

    #[test]
    fn the_kind_and_the_ground_form_come_together() {
        assert_eq!(
            refused(rounder(), |t| t.rounder = None),
            needs("rounder", "CornerRounder")
        );
        assert_eq!(
            refused(rounder(), |t| t.kind = Kind::Endmill),
            conflicts("rounder", "Endmill")
        );
        assert_eq!(
            refused(chamfer_mill(), |t| t.kind = Kind::CornerRounder),
            needs("rounder", "CornerRounder")
        );
        assert_eq!(
            refused(chamfer_mill(), |t| t.profile = drawn().profile),
            conflicts("profile", "ChamferMill")
        );
    }

    #[test]
    fn a_drawn_outline_must_be_sorted_and_have_width() {
        let set = |pts: &'static [(f64, f64)]| {
            move |t: &mut Tool| t.profile = Some(pts.iter().map(|&(r, h)| Pt { r, h }).collect())
        };
        assert_eq!(refused(drawn(), set(&[])), ToolError::ProfileEmpty);
        assert_eq!(
            refused(drawn(), set(&[(1.0, 5.0), (2.0, 4.0)])),
            ToolError::ProfileNotSorted
        );
        assert_eq!(
            refused(drawn(), set(&[(0.0, 0.0), (0.0, 4.0)])),
            ToolError::ProfileHasNoWidth
        );
        assert_eq!(
            refused(drawn(), set(&[(-1.0, 0.0), (2.0, 4.0)])),
            ToolError::Negative {
                field: "profile",
                value: -1.0
            }
        );
    }

    #[test]
    fn a_rounder_is_refused_for_each_way_its_numbers_can_disagree() {
        let rd =
            |change: fn(&mut Rounder)| refused(rounder(), |t| change(t.rounder.as_mut().unwrap()));
        assert_eq!(
            rd(|r| r.radius_error = -3.0),
            ToolError::ErrorSwallowsNominal {
                field: "radius_error",
                error: -3.0,
                nominal: 3.0
            }
        );
        assert_eq!(
            rd(|r| r.trail_wall = 90.0),
            ToolError::TrailOutOfRange {
                field: "trail_wall",
                value: 90.0
            }
        );
        assert_eq!(
            rd(|r| (r.trail_wall, r.trail_face) = (50.0, 40.0)),
            ToolError::NoArcLeft {
                trail_wall: 50.0,
                trail_face: 40.0
            }
        );
        // The catalogue's identity, pilot equal to the tangent cylinder,
        // is refused: a ground pilot is under it.
        assert_eq!(
            rd(|r| r.pilot = 6.0),
            ToolError::PilotNotRelieved {
                pilot: 6.0,
                effective_dia: 6.0
            }
        );
        assert_eq!(
            rd(|r| r.gauge_z = 3.0),
            ToolError::ArcCentreUnderTip {
                gauge_z: 3.0,
                arc_radius: 3.0
            }
        );
        assert_eq!(
            refused(rounder(), |t| t.dia = 5.0),
            ToolError::BodyNarrowerThanForm {
                dia: 5.0,
                field: "effective_dia",
                value: 6.0
            }
        );
    }

    #[test]
    fn a_chamfer_mill_is_refused_for_each_way_its_numbers_can_disagree() {
        let ch = |change: fn(&mut Chamfer)| {
            refused(chamfer_mill(), |t| change(t.chamfer.as_mut().unwrap()))
        };
        assert_eq!(
            ch(|c| c.angle = 180.0),
            ToolError::AngleOutOfRange { angle: 180.0 }
        );
        assert_eq!(
            ch(|c| c.angle_error = 90.0),
            ToolError::ErrorSwallowsNominal {
                field: "angle_error",
                error: 90.0,
                nominal: 90.0
            }
        );
        assert_eq!(
            ch(|c| (c.angle, c.angle_error) = (170.0, 15.0)),
            ToolError::AngleOutOfRange { angle: 185.0 }
        );
        assert_eq!(
            ch(|c| c.tip_dia = 0.0),
            ToolError::NotPositive {
                field: "tip_dia",
                value: 0.0
            }
        );
        assert_eq!(
            ch(|c| c.tip_dia = 8.0),
            ToolError::TipNotBelowGauge {
                tip_dia: 8.0,
                gauge_dia: 8.0
            }
        );
        assert_eq!(
            refused(chamfer_mill(), |t| t.dia = 7.0),
            ToolError::BodyNarrowerThanForm {
                dia: 7.0,
                field: "gauge_dia",
                value: 8.0
            }
        );
        // A gauge point 3 above the tip on a 90° cone puts the cone 2 wide
        // at the tip, wider than a 0.5 flat.
        match ch(|c| c.gauge_z = 3.0) {
            ToolError::ConeBelowTip {
                width_at_tip,
                tip_dia,
            } => assert!((width_at_tip - 2.0).abs() < 1e-9 && tip_dia == 0.5),
            other => panic!("refused for the wrong reason: {other}"),
        }
    }

    #[test]
    fn a_thread_is_a_taps_with_a_pitch_and_a_hole_narrower_than_the_tap() {
        let tap = || Tool {
            pitch: Some(1.0),
            hole_dia: Some(5.0),
            ..Tool::new(Kind::Tap, 6.0)
        };
        assert_eq!(tap().check(), Ok(()));
        // As a solid a tap is as wide as the hole it goes into.
        assert_eq!(tap().solid_dia(), 5.0);
        assert_eq!(Tool::new(Kind::Reamer, 6.0).solid_dia(), 6.0);
        assert_eq!(
            refused(tap(), |t| t.pitch = None),
            ToolError::Needs {
                field: "pitch",
                needed_by: "Tap"
            }
        );
        assert_eq!(
            refused(tap(), |t| t.hole_dia = None),
            ToolError::Needs {
                field: "hole_dia",
                needed_by: "Tap"
            }
        );
        assert_eq!(
            refused(tap(), |t| t.pitch = Some(0.0)),
            ToolError::NotPositive {
                field: "pitch",
                value: 0.0
            }
        );
        assert_eq!(
            refused(tap(), |t| t.hole_dia = Some(6.0)),
            ToolError::HoleNotUnderTap {
                hole_dia: 6.0,
                dia: 6.0
            }
        );
        assert_eq!(
            refused(tap(), |t| t.kind = Kind::Reamer),
            ToolError::Conflicts {
                field: "pitch",
                with: "Reamer"
            }
        );
    }

    /// A tool of this kind that declares every field the rules of its
    /// kind name.
    fn full(kind: Kind) -> Tool {
        let base = match kind {
            Kind::CornerRounder => rounder(),
            Kind::ChamferMill => chamfer_mill(),
            _ => Tool {
                flute_len: Some(20.0),
                neck_dia: Some(8.0),
                neck_len: Some(10.0),
                point: (kind == Kind::Drill).then_some(118.0),
                pitch: (kind == Kind::Tap).then_some(1.5),
                hole_dia: (kind == Kind::Tap).then_some(8.5),
                ..Tool::new(kind, 10.0)
            },
        };
        Tool {
            shank_dia: Some(12.0),
            stickout: Some(40.0),
            holder_nose_dia: Some(30.0),
            holder_nose_len: Some(15.0),
            holder_body_dia: Some(50.0),
            ..base
        }
    }

    #[test]
    fn a_field_the_rules_say_goes_beside_another_is_refused_without_it() {
        for kind in Kind::ALL.into_iter().filter(|k| *k != Kind::FormTool) {
            let tool = full(kind);
            assert_eq!(tool.check(), Ok(()), "{kind:?}");
            let mut named: Vec<&str> = kind
                .together()
                .iter()
                .flat_map(|g| g.iter())
                .copied()
                .collect();
            for (field, by) in kind.needed_by() {
                named.push(field);
                named.extend(*by);
                assert!(!by.contains(field), "{kind:?} {field}");
            }
            for field in named {
                assert!(tool.declares(field), "{kind:?} {field}");
                let mut without = tool.clone();
                without.take(field);
                assert!(!without.declares(field), "{kind:?} {field}");
            }
            let mut needed: Vec<&str> = kind.needed_by().iter().map(|(f, _)| *f).collect();
            needed.extend(kind.together().iter().flat_map(|g| g.iter()));
            for field in needed {
                let mut without = tool.clone();
                without.take(field);
                assert!(
                    matches!(without.check(), Err(ToolError::Needs { field: f, .. }) if f == field),
                    "{kind:?} {field}: {:?}",
                    without.check()
                );
            }
        }
        assert_eq!(Kind::named("Drill"), Some(Kind::Drill));
        assert_eq!(Kind::named("Mill"), None);
    }

    impl Tool {
        /// The tool with the field so named not declared.
        fn take(&mut self, field: &str) {
            match field {
                "point" => self.point = None,
                "flute_len" => self.flute_len = None,
                "shank_dia" => self.shank_dia = None,
                "neck_dia" => self.neck_dia = None,
                "neck_len" => self.neck_len = None,
                "stickout" => self.stickout = None,
                "holder_nose_dia" => self.holder_nose_dia = None,
                "holder_nose_len" => self.holder_nose_len = None,
                "holder_body_dia" => self.holder_body_dia = None,
                other => panic!("no field `{other}`"),
            }
        }
    }

    #[test]
    fn a_body_field_needs_what_places_it() {
        assert_eq!(
            refused(endmill(), |t| t.shank_dia = Some(12.0)),
            needs("flute_len", "shank_dia")
        );
        assert_eq!(
            refused(endmill(), |t| t.neck_dia = Some(8.0)),
            needs("neck_len", "neck_dia")
        );
        assert_eq!(
            refused(endmill(), |t| t.neck_len = Some(8.0)),
            needs("neck_dia", "neck_len")
        );
        assert_eq!(
            refused(endmill(), |t| (t.neck_dia, t.neck_len) =
                (Some(8.0), Some(5.0))),
            needs("flute_len", "neck_dia")
        );
        assert_eq!(
            refused(endmill(), |t| t.holder_nose_dia = Some(30.0)),
            needs("stickout", "holder_nose_dia")
        );
        assert_eq!(
            refused(endmill(), |t| {
                (t.stickout, t.holder_body_dia) = (Some(40.0), Some(50.0))
            }),
            needs("holder_nose_dia", "holder_body_dia")
        );
        assert_eq!(
            refused(endmill(), |t| {
                t.stickout = Some(40.0);
                (t.holder_nose_dia, t.holder_nose_len) = (Some(30.0), Some(15.0));
            }),
            needs("holder_body_dia", "holder_nose_len")
        );
        assert_eq!(
            refused(endmill(), |t| {
                t.stickout = Some(40.0);
                (t.holder_nose_dia, t.holder_body_dia) = (Some(30.0), Some(50.0));
            }),
            needs("holder_nose_len", "holder_body_dia")
        );
        assert_eq!(
            refused(endmill(), |t| t.kind = Kind::TSlotCutter),
            needs("flute_len", "TSlotCutter")
        );
        assert_eq!(
            refused(endmill(), |t| t.cut_top = Some(4.0)),
            needs("profile", "cut_top")
        );
        assert_eq!(
            refused(endmill(), |t| t.holder = Some("  ".to_string())),
            needs("a name", "holder")
        );
    }

    #[test]
    fn a_field_is_refused_where_the_outline_already_says_it() {
        assert_eq!(
            refused(drawn(), |t| t.flute_len = Some(6.0)),
            conflicts("flute_len", "profile")
        );
        assert_eq!(
            refused(rounder(), |t| t.flute_len = Some(6.0)),
            conflicts("flute_len", "CornerRounder")
        );
        assert_eq!(
            refused(rounder(), |t| (t.neck_dia, t.neck_len) =
                (Some(4.0), Some(10.0))),
            conflicts("neck_dia", "CornerRounder")
        );
        assert_eq!(
            refused(drawn(), |t| {
                (t.stickout, t.holder_nose_dia) = (Some(30.0), Some(32.0))
            }),
            conflicts("holder_nose_dia", "profile")
        );
        assert_eq!(
            refused(rounder(), |t| t.cut_top = Some(5.0)),
            conflicts("cut_top", "CornerRounder")
        );
    }

    #[test]
    fn a_ground_tool_is_held_as_a_rod_is() {
        for tool in [chamfer_mill(), rounder()] {
            let held = Tool {
                shank_dia: Some(tool.dia),
                stickout: Some(20.0),
                holder_nose_dia: Some(30.0),
                holder_nose_len: Some(15.0),
                holder_body_dia: Some(50.0),
                ..tool
            };
            assert_eq!(held.check(), Ok(()), "{held:?}");
            assert_eq!(
                refused(held.clone(), |t| t.holder_nose_len = None),
                needs("holder_nose_len", "holder_body_dia")
            );
            assert_eq!(
                refused(held.clone(), |t| t.stickout = None),
                needs("stickout", "holder_nose_dia")
            );
            assert_eq!(
                refused(held, |t| t.holder_nose_dia = Some(10.0)),
                ToolError::NoseNarrowerThanShank {
                    nose_dia: 10.0,
                    gripped_dia: 12.0
                }
            );
        }
        // The chamfer mill's flank runs out at 5.75 and the rounder's arc
        // at 6: the holder cannot start under either.
        let short = |tool: Tool, stickout: f64| Tool {
            stickout: Some(stickout),
            ..tool
        };
        assert_eq!(short(chamfer_mill(), 5.75).check(), Ok(()));
        assert_eq!(short(rounder(), 6.0).check(), Ok(()));
        for (tool, reach) in [(chamfer_mill(), 5.75), (rounder(), 6.0)] {
            assert_eq!(
                refused(tool, |t| t.stickout = Some(5.0)),
                ToolError::PastStickout {
                    what: "the top of the cut",
                    reach,
                    stickout: 5.0
                }
            );
        }
    }

    #[test]
    fn lengths_along_the_tool_must_fit_inside_one_another() {
        assert_eq!(
            refused(endmill(), |t| (t.gauge_len, t.stickout) =
                (Some(30.0), Some(40.0))),
            ToolError::GaugeShorterThanStickout {
                gauge_len: 30.0,
                stickout: 40.0
            }
        );
        assert_eq!(
            refused(endmill(), |t| (t.flute_len, t.stickout) =
                (Some(50.0), Some(40.0))),
            ToolError::PastStickout {
                what: "flute_len",
                reach: 50.0,
                stickout: 40.0
            }
        );
        let necked = Tool {
            flute_len: Some(12.0),
            neck_dia: Some(8.0),
            neck_len: Some(25.0),
            stickout: Some(37.0),
            ..endmill()
        };
        // A neck that ends exactly at the nose face is accepted.
        assert_eq!(necked.check(), Ok(()));
        assert_eq!(
            refused(necked, |t| t.stickout = Some(36.0)),
            ToolError::PastStickout {
                what: "flute_len plus neck_len",
                reach: 37.0,
                stickout: 36.0
            }
        );
        assert_eq!(
            refused(Tool::new(Kind::Ballmill, 6.0), |t| t.flute_len = Some(2.0)),
            ToolError::FlutesEndInsideBall {
                flute_len: 2.0,
                ball_radius: 3.0
            }
        );
    }

    #[test]
    fn diameters_must_agree_with_what_they_stand_beside() {
        assert_eq!(
            refused(rounder(), |t| t.shank_dia = Some(8.0)),
            ToolError::ShankNarrowerThanBody {
                shank_dia: 8.0,
                dia: 12.0
            }
        );
        let wide_shank = Tool {
            shank_dia: Some(16.0),
            ..rounder()
        };
        assert_eq!(wide_shank.check(), Ok(()));

        let fluted = Tool {
            flute_len: Some(20.0),
            ..endmill()
        };
        assert_eq!(
            refused(fluted.clone(), |t| {
                (t.neck_dia, t.neck_len) = (Some(10.0), Some(5.0))
            }),
            ToolError::NeckNotRelieved {
                neck_dia: 10.0,
                dia: 10.0
            }
        );
        let held = Tool {
            stickout: Some(40.0),
            holder_nose_dia: Some(30.0),
            holder_nose_len: Some(15.0),
            holder_body_dia: Some(50.0),
            ..fluted
        };
        assert_eq!(
            refused(held.clone(), |t| t.holder_body_dia = Some(20.0)),
            ToolError::NoseWiderThanBody {
                nose_dia: 30.0,
                body_dia: 20.0
            }
        );
        assert_eq!(
            refused(held, |t| t.holder_nose_dia = Some(9.0)),
            ToolError::NoseNarrowerThanShank {
                nose_dia: 9.0,
                gripped_dia: 10.0
            }
        );
    }

    #[test]
    fn the_cut_of_a_drawn_outline_must_lie_on_the_drawing() {
        assert_eq!(
            refused(drawn(), |t| t.cut_top = Some(11.0)),
            ToolError::CutAboveProfile {
                cut_top: 11.0,
                drawn_top: 10.0
            }
        );
        assert_eq!(
            refused(drawn(), |t| t.cut_bottom = Some(-1.0)),
            ToolError::Negative {
                field: "cut_bottom",
                value: -1.0
            }
        );
        assert_eq!(
            refused(drawn(), |t| (t.cut_bottom, t.cut_top) =
                (Some(5.0), Some(5.0))),
            ToolError::EmptyCut {
                bottom: 5.0,
                top: 5.0
            }
        );
        // Above a cut that stops at 3 the drawing is 12 wide at its widest.
        assert_eq!(
            refused(drawn(), |t| (t.cut_top, t.shank_dia) =
                (Some(3.0), Some(10.0))),
            ToolError::ShankNarrowerThanRelief {
                shank_dia: 10.0,
                relief_dia: 12.0
            }
        );
    }

    #[test]
    fn every_refusal_says_why_in_words() {
        let said = ToolError::PilotNotRelieved {
            pilot: 6.0,
            effective_dia: 6.0,
        }
        .to_string();
        assert!(
            said.contains("pilot (6)") && said.contains("relieved"),
            "{said}"
        );
        assert_eq!(
            needs("flute_len", "shank_dia").to_string(),
            "shank_dia needs flute_len"
        );
    }
}
