//! The tool as declared, and the exact forms ground into it.

use bedev_math::Portable as _;

/// A point of a tool's outline: `r` from the tool axis, `h` from the tip
/// along it. Millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub r: f64,
    pub h: f64,
}

/// What kind of cutter a tool is. The kind says which of its surfaces have
/// teeth, which an outline alone cannot: a long-reach endmill and a T-slot
/// cutter are both a short flute under a neck, and only one cuts on its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A flat-ended rod that cuts on its end and its side.
    Endmill,
    /// A ball-ended rod.
    Ballmill,
    /// A rod that cuts on its ground point only. One that drills states the
    /// point's angle and how long its flutes are.
    Drill,
    /// A disc on a neck, with teeth on its rim only.
    TSlotCutter,
    /// A cutter whose outline is drawn.
    FormTool,
    /// A cutter ground with a concave quarter-round arc.
    CornerRounder,
    /// A cutter ground with a cone.
    ChamferMill,
    /// A rod that cuts a thread into the walls of a hole as it is fed a
    /// pitch for each turn. It states its pitch and the diameter of the
    /// hole it goes into.
    Tap,
    /// A rod that takes a little off the walls of a hole with its side,
    /// to leave the hole of its own diameter.
    Reamer,
    /// A bar with one cutting edge at its end, which leaves a hole of
    /// the diameter the edge turns at.
    BoringBar,
}

impl Kind {
    /// Every kind there is.
    pub const ALL: [Kind; 10] = [
        Kind::Endmill,
        Kind::Ballmill,
        Kind::Drill,
        Kind::TSlotCutter,
        Kind::FormTool,
        Kind::CornerRounder,
        Kind::ChamferMill,
        Kind::Tap,
        Kind::Reamer,
        Kind::BoringBar,
    ];

    /// The kind project text spells so, if it is one.
    pub fn named(word: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.name() == word)
    }

    /// The kind's name as project text spells it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Endmill => "Endmill",
            Kind::Ballmill => "Ballmill",
            Kind::Drill => "Drill",
            Kind::TSlotCutter => "TSlotCutter",
            Kind::FormTool => "FormTool",
            Kind::CornerRounder => "CornerRounder",
            Kind::ChamferMill => "ChamferMill",
            Kind::Tap => "Tap",
            Kind::Reamer => "Reamer",
            Kind::BoringBar => "BoringBar",
        }
    }
}

/// A tool as declared. Lengths are millimetres; heights are measured from
/// the tip along the tool axis.
///
/// Most fields are optional, and an absent field means nothing is known,
/// never a default. `Tool::check` says whether the fields present describe
/// one possible tool; everything that derives from a tool expects one that
/// passed it.
#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub kind: Kind,
    /// The cutting diameter of a rod. For a corner rounder and a chamfer
    /// mill this is the body's outside diameter: clearance, which nothing
    /// positions from.
    pub dia: f64,
    /// A drawn outline, sorted by height, with straight segments between
    /// its points.
    pub profile: Option<Vec<Pt>>,
    /// The ground arc and its clearance record. Present exactly on a
    /// `CornerRounder`.
    pub rounder: Option<Rounder>,
    /// The ground cone and its clearance record. Present exactly on a
    /// `ChamferMill`.
    pub chamfer: Option<Chamfer>,
    /// The included angle of a drill's point, in degrees: the cone its two
    /// lips sweep. Only a `Drill` declares it, and with it `flute_len`.
    pub point: Option<f64>,
    /// How far a tap goes along its axis in one turn: the pitch of the
    /// thread it cuts. Only a `Tap` declares it, and with it `hole_dia`.
    pub pitch: Option<f64>,
    /// The diameter of the hole a tap goes into, which is less than the
    /// tap's own: the thread is cut into the walls of that hole, between
    /// the two diameters. Only a `Tap` declares it, and with it `pitch`.
    pub hole_dia: Option<f64>,
    /// The radius of the round between an end mill's flat end and its
    /// side. Only an `Endmill` declares it, and it is under half the
    /// diameter. Absent means the corner is sharp.
    pub corner_radius: Option<f64>,
    /// Where the flutes end. Only a rod declares it: a drawn outline's top
    /// point and a ground form's run-out already say where cutting stops.
    pub flute_len: Option<f64>,
    /// The shank's diameter: above the flutes on a rod, above the outline's
    /// top point on a drawn tool.
    pub shank_dia: Option<f64>,
    /// The diameter of a relieved neck between the flutes and the shank.
    /// It comes with `neck_len` or not at all, starts where the flutes end,
    /// and is narrower than the cutting diameter.
    ///
    /// A neck is above the flutes and removes nothing, so it does not make
    /// a tool that can undercut. A tool whose cutting outline narrows going
    /// up has to be drawn.
    pub neck_dia: Option<f64>,
    /// The neck's length, from where the flutes end.
    pub neck_len: Option<f64>,
    /// How far the tool sticks out of its holder: the height of the
    /// holder's nose face.
    pub stickout: Option<f64>,
    /// From the tip to the spindle's gauge line.
    pub gauge_len: Option<f64>,
    /// The whole tool, from its tip to the end of its shank, out of any
    /// holder.
    pub overall_len: Option<f64>,
    /// A name for the holder, for people. No geometry comes from it.
    pub holder: Option<String>,
    /// The diameter of the holder's nose, its narrow end, whose face is at
    /// `stickout`.
    pub holder_nose_dia: Option<f64>,
    /// How far the nose runs from its face to where the holder's body
    /// begins. It comes with `holder_body_dia` or not at all.
    pub holder_nose_len: Option<f64>,
    /// The diameter of the holder's body, above the nose.
    pub holder_body_dia: Option<f64>,
    /// The holder's outside as it is drawn: points of how far back from
    /// its nose face and the diameter there, going back, with straight
    /// lines between them. From the last point back it keeps that
    /// diameter. Empty for a holder that is not drawn; with points, the
    /// nose and body numbers say nothing.
    pub holder_outline: Vec<(f64, f64)>,
    /// How many flutes the cutter has.
    pub flute_count: Option<usize>,
    /// Where a drawn outline starts to cut. Below it the tool is solid but
    /// may not be relied on for contact. Absent means the tip.
    pub cut_bottom: Option<f64>,
    /// Where a drawn outline stops cutting. Everything drawn above it is
    /// relieved body that removes nothing. Absent means the outline's top
    /// point.
    pub cut_top: Option<f64>,
}

impl Tool {
    /// A tool of this kind and diameter with nothing else declared.
    pub fn new(kind: Kind, dia: f64) -> Tool {
        Tool {
            kind,
            dia,
            profile: None,
            rounder: None,
            chamfer: None,
            point: None,
            pitch: None,
            hole_dia: None,
            corner_radius: None,
            flute_len: None,
            shank_dia: None,
            neck_dia: None,
            neck_len: None,
            stickout: None,
            gauge_len: None,
            overall_len: None,
            holder: None,
            holder_nose_dia: None,
            holder_nose_len: None,
            holder_body_dia: None,
            holder_outline: Vec::new(),
            flute_count: None,
            cut_bottom: None,
            cut_top: None,
        }
    }

    /// How long a drill's point is: how far its tip stands beyond where
    /// its full diameter begins. `None` for a tool that declares no point.
    pub fn point_len(&self) -> Option<f64> {
        let half = (self.point? / 2.0).to_radians();
        Some(self.dia / 2.0 / half.ptan())
    }

    /// The diameter the tool is as a solid: its own, but for a tap, which
    /// is as wide as the hole it goes into. A thread is no shape of the
    /// part or of the stock, so a tap in the hole it is made for takes
    /// nothing from either.
    pub fn solid_dia(&self) -> f64 {
        match (self.kind, self.hole_dia) {
            (Kind::Tap, Some(hole_dia)) => hole_dia,
            _ => self.dia,
        }
    }

    /// The ground arc of a corner rounder. `None` for every other tool.
    pub fn ground_arc(&self) -> Option<GroundArc> {
        let rd = self.rounder.as_ref()?;
        let r = rd.arc_radius();
        Some(GroundArc {
            r,
            rc: rd.effective_radius() + r,
            hc: rd.gauge_z - r,
            trail_wall: rd.trail_wall,
            trail_face: rd.trail_face,
        })
    }

    /// The ground cone of a chamfer mill. `None` for every other tool.
    pub fn ground_cone(&self) -> Option<GroundCone> {
        let ch = self.chamfer.as_ref()?;
        let phi_half = ch.phi_half();
        Some(GroundCone {
            phi_half,
            h_apex: ch.gauge_z - (ch.gauge_dia / 2.0) / phi_half.ptan(),
            tip_r: ch.tip_dia / 2.0,
            body_r: self.dia / 2.0,
        })
    }
}

/// A corner rounder as declared: the ground arc, and beside it the relieved
/// surfaces that exist so the tool does not touch there.
///
/// `radius` is the arc's nominal radius and the tool's identity: an arc that
/// came off the grinder two hundredths small is not a different tool, so
/// what it measured is carried as `radius_error`. `effective_dia` and
/// `gauge_z` are actual: the two numbers a presetter hands back.
///
/// `pilot` is a clearance record, and positioning never reads it. On a
/// catalogue drawing the arc is tangent to the pilot, so the arc centre's
/// radius less the arc radius equals the pilot's radius exactly. On a ground
/// tool the pilot is relieved under that, and positioning from it would cut
/// into the wall by the relief.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rounder {
    /// The arc's radius, nominal.
    pub radius: f64,
    /// The diameter of the cylinder the arc is tangent to: the wall the
    /// round lands on. Actual.
    pub effective_dia: f64,
    /// The height of the plane the arc is tangent to: the face the round
    /// lands on. Actual.
    pub gauge_z: f64,
    /// The relieved pilot's diameter. Clearance only.
    pub pilot: f64,
    /// What the arc measured, less `radius`.
    pub radius_error: f64,
    /// Degrees the arc falls short of tangency at its wall end.
    pub trail_wall: f64,
    /// Degrees the arc falls short of tangency at its face end.
    pub trail_face: f64,
    /// Whether these numbers came off a presetter rather than a catalogue.
    pub measured: bool,
}

impl Rounder {
    /// The radius of the arc that cuts: nominal plus what it measured.
    pub fn arc_radius(&self) -> f64 {
        self.radius + self.radius_error
    }

    /// The radius of the cylinder the arc is tangent to. This, not the
    /// pilot, is how far the tool axis stands off the finished wall.
    pub fn effective_radius(&self) -> f64 {
        self.effective_dia / 2.0
    }

    /// How far the pilot is ground under the cylinder the arc is tangent
    /// to. Reported, never applied.
    pub fn relief(&self) -> f64 {
        self.effective_radius() - self.pilot / 2.0
    }

    /// The step the finished blend carries at its wall end because the arc
    /// ran out before tangency: `R(1 - cos trail_wall)`.
    pub fn wall_step(&self) -> f64 {
        self.arc_radius() * (1.0 - self.trail_wall.to_radians().pcos())
    }

    /// The same step at the face end.
    pub fn face_step(&self) -> f64 {
        self.arc_radius() * (1.0 - self.trail_face.to_radians().pcos())
    }
}

/// A chamfer mill as declared: the ground cone, and beside it the relieved
/// tip flat that exists so the tool does not touch there.
///
/// `angle` is the cone's nominal included angle and the tool's identity;
/// what it measured is carried as `angle_error`. `gauge_dia` at `gauge_z` is
/// one measured point on the cone, and with the actual angle it fixes the
/// cone in the tool's frame.
///
/// `tip_dia` is a clearance record, and positioning never reads it. A
/// catalogue draws the cone coming to a point; every ground tool has a flat
/// there, so the cone's apex is `(tip_dia/2)/tan(half angle)` beyond the
/// physical tip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chamfer {
    /// The included angle, nominal, degrees.
    pub angle: f64,
    /// What the cone measured, less `angle`, degrees.
    pub angle_error: f64,
    /// The diameter of one measured point on the cone. Actual.
    pub gauge_dia: f64,
    /// The height of that point. Actual.
    pub gauge_z: f64,
    /// The tip flat's diameter. Clearance only.
    pub tip_dia: f64,
    /// Whether these numbers came off a presetter rather than a catalogue.
    pub measured: bool,
}

impl Chamfer {
    /// The `gauge_z` of a cone that ends at its tip flat: the height at
    /// which a cone of this angle is `gauge_dia` wide, from a flat `tip_dia`
    /// wide. `None` when the numbers make no cone.
    pub fn gauge_z_at_flat(angle: f64, gauge_dia: f64, tip_dia: f64) -> Option<f64> {
        let ok = angle > 0.0 && angle < 180.0 && tip_dia > 0.0 && gauge_dia > tip_dia;
        ok.then(|| (gauge_dia - tip_dia) / 2.0 / (angle / 2.0).to_radians().ptan())
    }

    /// The height at which the cone starts: 0 on a cone that ends at its
    /// flat, more when a straight land runs below it.
    pub fn land(&self) -> f64 {
        let t = self.phi_half().ptan();
        self.gauge_z - (self.gauge_dia / 2.0) / t + (self.tip_dia / 2.0) / t
    }

    /// The included angle that cuts: nominal plus what it measured.
    pub fn actual_angle(&self) -> f64 {
        self.angle + self.angle_error
    }

    /// The flank's angle from the tool axis, radians, from the actual angle.
    pub fn phi_half(&self) -> f64 {
        (self.actual_angle() / 2.0).to_radians()
    }
}

/// The ground arc of a corner rounder, and nothing else: the only geometry
/// of the tool that positioning may read. It has no pilot, no body and no
/// shank, so nothing holding one can position from a relieved surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundArc {
    /// The radius of the arc that cuts.
    pub r: f64,
    /// The arc centre's distance from the tool axis.
    pub rc: f64,
    /// The arc centre's height.
    pub hc: f64,
    /// Degrees short of tangency at the wall end.
    pub trail_wall: f64,
    /// Degrees short of tangency at the face end.
    pub trail_face: f64,
}

impl GroundArc {
    /// The radius of the cylinder the arc is tangent to: how far the tool
    /// axis stands off the finished wall.
    pub fn effective_radius(&self) -> f64 {
        self.rc - self.r
    }

    /// The height of the plane the arc is tangent to.
    pub fn gauge_z(&self) -> f64 {
        self.hc + self.r
    }

    /// The virtual sharp corner: where the tangent cylinder and the tangent
    /// plane meet. This is the point that follows the edge being rounded.
    pub fn virtual_sharp_corner(&self) -> Pt {
        Pt {
            r: self.effective_radius(),
            h: self.gauge_z(),
        }
    }

    /// The height at which the cutting edge stops: under `gauge_z` by the
    /// face end's trail-off.
    pub fn cutting_top(&self) -> f64 {
        self.hc + self.r * self.trail_face.to_radians().pcos()
    }

    /// The height at which the cutting edge starts: over the wall-tangent
    /// point by the wall end's trail-off.
    pub fn cutting_bottom(&self) -> f64 {
        self.hc + self.r * self.trail_wall.to_radians().psin()
    }

    /// The point of the arc `phi_deg` degrees from its wall-tangent end.
    /// At 0 the arc runs along the tool axis, at `(rc - r, hc)`. At 90 it
    /// runs square to the axis, at `(rc, hc + r)`.
    pub fn at(&self, phi_deg: f64) -> Pt {
        let phi = phi_deg.to_radians();
        Pt {
            r: self.rc - self.r * phi.pcos(),
            h: self.hc + self.r * phi.psin(),
        }
    }
}

/// The ground cone of a chamfer mill, and nothing else: the flank's slope
/// and apex, and the two radii that bound the flank. The bounds say where
/// the form runs out, never where anything is positioned from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundCone {
    /// The flank's angle from the tool axis, radians, from the actual angle.
    pub phi_half: f64,
    /// The apex's height. Negative on a ground tool: the tip flat puts the
    /// apex beyond the physical tip.
    pub h_apex: f64,
    /// The tip flat's radius, where the flank starts.
    pub tip_r: f64,
    /// The body's radius, where the flank runs out.
    pub body_r: f64,
}

impl GroundCone {
    /// The cone's radius at height `h`.
    pub fn radius_at(&self, h: f64) -> f64 {
        (h - self.h_apex) * self.phi_half.ptan()
    }

    /// The height at which the cone has radius `r`.
    pub fn height_at_radius(&self, r: f64) -> f64 {
        self.h_apex + r / self.phi_half.ptan()
    }

    /// The height at which the flank starts: the edge of the tip flat.
    pub fn cutting_bottom(&self) -> f64 {
        self.height_at_radius(self.tip_r)
    }

    /// The height at which the flank runs out into the body. Above it the
    /// tool removes nothing.
    pub fn flank_top(&self) -> f64 {
        self.height_at_radius(self.body_r)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn near(got: f64, want: f64) {
        assert!((got - want).abs() < 1e-9, "{got} is not {want}");
    }

    pub(crate) fn rounder() -> Tool {
        Tool {
            rounder: Some(Rounder {
                radius: 3.0,
                effective_dia: 6.0,
                gauge_z: 6.0,
                pilot: 5.94,
                radius_error: 0.0,
                trail_wall: 0.0,
                trail_face: 0.0,
                measured: false,
            }),
            ..Tool::new(Kind::CornerRounder, 12.0)
        }
    }

    /// A 90° mill whose gauge point, angle and flat agree: the apex is
    /// `(tip_dia/2)/tan 45°` = 0.25 beyond the tip.
    pub(crate) fn chamfer_mill() -> Tool {
        Tool {
            chamfer: Some(Chamfer {
                angle: 90.0,
                angle_error: 0.0,
                gauge_dia: 8.0,
                gauge_z: 3.75,
                tip_dia: 0.5,
                measured: false,
            }),
            ..Tool::new(Kind::ChamferMill, 12.0)
        }
    }

    #[test]
    fn the_ground_arc_is_tangent_to_the_declared_cylinder_and_plane() {
        let arc = rounder().ground_arc().unwrap();
        near(arc.rc, 6.0);
        near(arc.hc, 3.0);
        near(arc.effective_radius(), 3.0);
        near(arc.gauge_z(), 6.0);
        assert_eq!(arc.virtual_sharp_corner(), Pt { r: 3.0, h: 6.0 });
        let (lo, hi) = (arc.at(0.0), arc.at(90.0));
        near(lo.r, arc.effective_radius());
        near(lo.h, arc.hc);
        near(hi.r, arc.rc);
        near(hi.h, arc.gauge_z());
    }

    #[test]
    fn a_radius_error_resizes_the_arc_and_leaves_the_measured_datums_alone() {
        let mut tool = rounder();
        let rd = tool.rounder.as_mut().unwrap();
        (rd.effective_dia, rd.gauge_z, rd.radius_error) = (6.01, 5.99, -0.02);
        let arc = tool.ground_arc().unwrap();
        near(arc.r, 2.98);
        near(arc.effective_radius(), 6.01 / 2.0);
        near(arc.gauge_z(), 5.99);
    }

    #[test]
    fn the_relief_is_the_gap_between_the_pilot_and_the_tangent_cylinder() {
        let rd = rounder().rounder.unwrap();
        near(rd.relief(), 0.03);
    }

    #[test]
    fn a_trail_off_shortens_the_arc_and_leaves_a_step() {
        let mut tool = rounder();
        let rd = tool.rounder.as_mut().unwrap();
        (rd.trail_wall, rd.trail_face) = (4.0, 1.5);
        let rd = *rd;
        let arc = tool.ground_arc().unwrap();
        // The edge starts and stops at the arc's own trailed ends.
        near(arc.cutting_bottom(), arc.at(4.0).h);
        near(arc.cutting_top(), arc.at(90.0 - 1.5).h);
        assert!(arc.cutting_bottom() > arc.hc && arc.cutting_top() < arc.gauge_z());
        // The step is how far the trailed end stands off the tangent surface.
        near(rd.wall_step(), arc.at(4.0).r - arc.effective_radius());
        near(rd.face_step(), arc.gauge_z() - arc.at(90.0 - 1.5).h);
    }

    #[test]
    fn the_ground_cone_passes_through_its_gauge_point() {
        let cone = chamfer_mill().ground_cone().unwrap();
        near(cone.h_apex, -0.25);
        near(cone.radius_at(3.75), 4.0);
        near(cone.height_at_radius(4.0), 3.75);
        near(cone.cutting_bottom(), 0.0);
        near(cone.flank_top(), 5.75);
        near(chamfer_mill().chamfer.unwrap().land(), 0.0);
    }

    #[test]
    fn an_angle_error_tilts_the_cone_about_its_gauge_point() {
        let mut tool = chamfer_mill();
        let ch = tool.chamfer.as_mut().unwrap();
        (ch.angle_error, ch.tip_dia) = (-0.5, 0.6);
        let cone = tool.ground_cone().unwrap();
        near(cone.phi_half, (89.5f64 / 2.0).to_radians());
        near(cone.radius_at(3.75), 4.0);
    }

    #[test]
    fn the_gauge_height_of_a_cone_that_ends_at_its_flat_has_no_land() {
        let gauge_z = Chamfer::gauge_z_at_flat(60.0, 10.0, 1.0).unwrap();
        let ch = Chamfer {
            angle: 60.0,
            angle_error: 0.0,
            gauge_dia: 10.0,
            gauge_z,
            tip_dia: 1.0,
            measured: false,
        };
        near(ch.land(), 0.0);
        assert_eq!(Chamfer::gauge_z_at_flat(60.0, 1.0, 1.0), None);
        assert_eq!(Chamfer::gauge_z_at_flat(180.0, 10.0, 1.0), None);
    }

    #[test]
    fn only_the_ground_kinds_hand_over_a_ground_form() {
        let rod = Tool::new(Kind::Endmill, 10.0);
        assert_eq!(rod.ground_arc(), None);
        assert_eq!(rod.ground_cone(), None);
        assert_eq!(rounder().ground_cone(), None);
        assert_eq!(chamfer_mill().ground_arc(), None);
    }
}
