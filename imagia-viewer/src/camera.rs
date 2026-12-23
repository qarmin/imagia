//! Where the picture lies in the picture area, in pixels of the screen: fitting, zooming, panning.

use crate::config::Antialias;

pub const MIN_ZOOM: f64 = 0.0001;
pub const MAX_ZOOM: f64 = 10_000.0;
/// A zoom this close to 1:1 becomes exactly that.
const SNAP: f64 = 0.01;
/// Pixels of the picture this large are drawn as squares by [`Antialias::Auto`].
const SQUARES_FROM: f64 = 4.0;
/// Pixels of the screen a second at a velocity of 1, for each unit of the display's scale.
const PAN_SPEED: f64 = 400.0;
const ACCELERATION: f64 = 2.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scaling {
    /// The zoom the user chose.
    Fixed,
    /// The picture fills the area, small ones too.
    FitStretch,
    /// 1:1 when that fits, else as large as fits.
    FitBest,
}

/// A rectangle on whole pixels of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    area: Point,
    picture: Option<(u32, u32)>,
    /// The middle of the picture, from the top left of the area.
    center: Point,
    /// Pixels of the screen a pixel of the picture takes.
    zoom: f64,
    scaling: Scaling,
}

impl Camera {
    pub fn new(scaling: Scaling) -> Self {
        Self {
            area: Point::default(),
            picture: None,
            center: Point::default(),
            zoom: 1.0,
            scaling,
        }
    }

    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    pub fn scaling(&self) -> Scaling {
        self.scaling
    }

    pub fn is_original_size(&self) -> bool {
        self.scaling == Scaling::Fixed && self.zoom.to_bits() == 1.0_f64.to_bits()
    }

    /// The middle of the picture stays as far from the middle of the area as it was.
    pub fn set_area(&mut self, width: f64, height: f64) {
        self.center.x += (width - self.area.x) / 2.0;
        self.center.y += (height - self.area.y) / 2.0;
        self.area = Point::new(width, height);
        self.settle();
    }

    pub fn set_picture(&mut self, size: Option<(u32, u32)>) {
        self.picture = size;
        self.settle();
    }

    pub fn set_scaling(&mut self, scaling: Scaling) {
        self.scaling = scaling;
        self.settle();
    }

    pub fn set_original_size(&mut self) {
        self.zoom = 1.0;
        self.set_scaling(Scaling::Fixed);
    }

    /// Multiplies the zoom; what lies under `anchor` stays there.
    pub fn zoom_by(&mut self, factor: f64, anchor: Point) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let wanted = self.zoom * factor;
        // A step finer than the snap (a held key, a touchpad) could never leave 1:1 again.
        let is_coarse = (factor - 1.0).abs() >= SNAP;
        let zoom = if is_coarse && (wanted - 1.0).abs() < SNAP {
            1.0
        } else {
            wanted.clamp(MIN_ZOOM, MAX_ZOOM)
        };
        let change = zoom / self.zoom;
        self.center.x = (self.center.x - anchor.x).mul_add(change, anchor.x);
        self.center.y = (self.center.y - anchor.y).mul_add(change, anchor.y);
        self.zoom = zoom;
        self.set_scaling(Scaling::Fixed);
    }

    pub fn middle(&self) -> Point {
        Point::new(self.area.x / 2.0, self.area.y / 2.0)
    }

    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.center.x += dx;
        self.center.y += dy;
        self.set_scaling(Scaling::Fixed);
    }

    pub fn placement(&self) -> Option<Placement> {
        let (width, height) = self.picture?;
        let (width, height) = (
            (f64::from(width) * self.zoom).ceil(),
            (f64::from(height) * self.zoom).ceil(),
        );
        Some(Placement {
            x: (self.center.x - width / 2.0).ceil(),
            y: (self.center.y - height / 2.0).ceil(),
            width,
            height,
        })
    }

    /// What lies in the area of the picture, from the top left of the picture, with a margin around the area given as a
    /// share of it. `None` when the picture is outside.
    pub fn part_in_area(&self, margin: f64) -> Option<Placement> {
        let whole = self.placement()?;
        let along = |start: f64, length: f64, area: f64| {
            let margin = (area * margin).ceil();
            let from = (-margin - start).max(0.0);
            let to = (area + margin - start).min(length);
            (to > from).then_some((from, to - from))
        };
        let (x, width) = along(whole.x, whole.width, self.area.x)?;
        let (y, height) = along(whole.y, whole.height, self.area.y)?;
        Some(Placement { x, y, width, height })
    }

    fn settle(&mut self) {
        match self.scaling {
            Scaling::Fixed => self.keep_in_touch(),
            Scaling::FitStretch => self.fit(true),
            Scaling::FitBest => self.fit(false),
        }
    }

    fn fit(&mut self, stretch: bool) {
        self.center = self.middle();
        let Some((width, height)) = self.picture else { return };
        let fitting = (self.area.x / f64::from(width.max(1))).min(self.area.y / f64::from(height.max(1)));
        let fitting = fitting.clamp(MIN_ZOOM, MAX_ZOOM);
        self.zoom = if stretch { fitting } else { fitting.min(1.0) };
    }

    /// The picture may leave the area no further than to touch its edge.
    fn keep_in_touch(&mut self) {
        let Some((width, height)) = self.picture else { return };
        let (reach_x, reach_y) = (f64::from(width) * self.zoom / 2.0, f64::from(height) * self.zoom / 2.0);
        self.center.x = self.center.x.clamp(-reach_x, self.area.x.max(0.0) + reach_x);
        self.center.y = self.center.y.clamp(-reach_y, self.area.y.max(0.0) + reach_y);
    }
}

impl Antialias {
    pub fn is_smooth(self, zoom: f64) -> bool {
        match self {
            Self::Auto => zoom < SQUARES_FROM,
            Self::Always => true,
            Self::Never => false,
        }
    }

    /// The other look than the one on the screen.
    #[must_use]
    pub fn toggled(self, zoom: f64) -> Self {
        if self.is_smooth(zoom) {
            Self::Never
        } else {
            Self::Always
        }
    }
}

/// Which way a held key moves something, as a pair of keys drives it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    None,
    Positive,
    Negative,
}

impl Direction {
    const fn sign(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Positive => 1.0,
            Self::Negative => -1.0,
        }
    }
}

/// A movement that gathers speed for as long as its key is down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Drive {
    direction: Direction,
    velocity: f64,
}

impl Drive {
    /// How far it goes in `seconds`.
    fn step(&mut self, seconds: f64) -> f64 {
        let sign = self.direction.sign();
        if self.velocity * sign <= 0.0 {
            self.velocity = 0.0;
        }
        self.velocity += sign * seconds * ACCELERATION / (self.velocity.abs() + 1.0);
        self.velocity * seconds
    }

    fn press(&mut self, direction: Direction) {
        self.direction = direction;
    }

    fn release(&mut self, direction: Direction) {
        if self.direction == direction {
            *self = Self::default();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
    Zoom,
}

/// Panning and zooming by keys held down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flight {
    horizontal: Drive,
    vertical: Drive,
    zoom: Drive,
}

impl Flight {
    fn drive(&mut self, axis: Axis) -> &mut Drive {
        match axis {
            Axis::Horizontal => &mut self.horizontal,
            Axis::Vertical => &mut self.vertical,
            Axis::Zoom => &mut self.zoom,
        }
    }

    pub fn press(&mut self, axis: Axis, direction: Direction) {
        self.drive(axis).press(direction);
    }

    pub fn release(&mut self, axis: Axis, direction: Direction) {
        self.drive(axis).release(direction);
    }

    pub fn is_moving(&self) -> bool {
        [self.horizontal, self.vertical, self.zoom]
            .iter()
            .any(|drive| drive.direction != Direction::None)
    }

    pub fn advance(&mut self, camera: &mut Camera, seconds: f64, scale: f64) {
        if self.zoom.direction != Direction::None {
            let step = self.zoom.step(seconds);
            let factor = if step > 0.0 { 1.0 + step } else { 1.0 / (1.0 - step) };
            camera.zoom_by(factor, camera.middle());
        }
        if self.horizontal.direction != Direction::None || self.vertical.direction != Direction::None {
            let speed = PAN_SPEED * scale;
            camera.pan(
                self.horizontal.step(seconds) * speed,
                self.vertical.step(seconds) * speed,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera(scaling: Scaling, picture: (u32, u32)) -> Camera {
        let mut camera = Camera::new(scaling);
        camera.set_area(600.0, 400.0);
        camera.set_picture(Some(picture));
        camera
    }

    #[test]
    fn best_fit_keeps_a_small_picture_and_shrinks_a_large_one() {
        let small = camera(Scaling::FitBest, (100, 50));
        assert_eq!(
            small.placement(),
            Some(Placement {
                x: 250.0,
                y: 175.0,
                width: 100.0,
                height: 50.0
            })
        );
        let large = camera(Scaling::FitBest, (1200, 400));
        assert_eq!(large.zoom(), 0.5);
        assert_eq!(camera(Scaling::FitStretch, (100, 50)).zoom(), 6.0);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer_and_fixes_the_scale() {
        let mut camera = camera(Scaling::FitBest, (100, 100));
        let anchor = Point::new(260.0, 160.0);
        camera.zoom_by(2.0, anchor);
        assert_eq!(camera.scaling(), Scaling::Fixed);
        let placed = camera.placement().unwrap();
        assert_eq!((placed.x, placed.y), (240.0, 140.0), "10 pixels inside became 20");
        camera.zoom_by(1.0 / 2.003, anchor);
        assert_eq!(camera.zoom(), 1.0, "close to 1:1 snaps to it");
        assert!(camera.is_original_size());
    }

    #[test]
    fn the_zoom_has_limits_and_ignores_nonsense() {
        let mut camera = camera(Scaling::Fixed, (100, 100));
        for _ in 0..100 {
            camera.zoom_by(1000.0, Point::default());
        }
        assert_eq!(camera.zoom(), MAX_ZOOM);
        for _ in 0..100 {
            camera.zoom_by(0.001, Point::default());
        }
        assert_eq!(camera.zoom(), MIN_ZOOM);
        for nonsense in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            camera.zoom_by(nonsense, Point::default());
        }
        assert_eq!(camera.zoom(), MIN_ZOOM);
    }

    #[test]
    fn a_panned_picture_stops_at_the_edge_of_the_area() {
        let mut camera = camera(Scaling::FitBest, (100, 100));
        camera.pan(5000.0, -5000.0);
        let placed = camera.placement().unwrap();
        assert_eq!((placed.x, placed.y + placed.height), (600.0, 0.0));
    }

    #[test]
    fn a_resize_keeps_a_fixed_picture_centered_and_refits_a_fitted_one() {
        let mut fixed = camera(Scaling::Fixed, (100, 100));
        fixed.set_picture(Some((100, 100)));
        let before = fixed.placement().unwrap();
        fixed.set_area(700.0, 400.0);
        assert_eq!(fixed.placement().unwrap().x, before.x + 50.0);
        let mut fitted = camera(Scaling::FitStretch, (100, 100));
        fitted.set_area(200.0, 200.0);
        assert_eq!(fitted.zoom(), 2.0);
    }

    #[test]
    fn an_area_without_size_and_a_huge_picture_do_not_break_the_arithmetic() {
        let mut camera = Camera::new(Scaling::FitBest);
        camera.set_picture(Some((u32::MAX, 1)));
        camera.set_area(0.0, 0.0);
        assert!(camera.placement().unwrap().width.is_finite());
        camera.pan(1.0, 1.0);
        assert!(camera.placement().unwrap().x.is_finite());
    }

    #[test]
    fn toggling_antialiasing_always_changes_the_look() {
        for zoom in [0.5, 3.9, 4.0, 20.0] {
            for from in [Antialias::Auto, Antialias::Always, Antialias::Never] {
                assert_ne!(
                    from.toggled(zoom).is_smooth(zoom),
                    from.is_smooth(zoom),
                    "{from:?} at {zoom}"
                );
            }
        }
    }

    #[test]
    fn a_held_key_gathers_speed_and_stops_when_let_go() {
        let mut camera = camera(Scaling::Fixed, (100, 100));
        let mut flight = Flight::default();
        flight.press(Axis::Horizontal, Direction::Positive);
        assert!(flight.is_moving());
        let x = |camera: &Camera| camera.center.x;
        let start = x(&camera);
        flight.advance(&mut camera, 0.1, 1.0);
        let first = x(&camera) - start;
        flight.advance(&mut camera, 0.1, 1.0);
        assert!(first > 0.0 && x(&camera) - start - first > first);
        flight.release(Axis::Horizontal, Direction::Negative);
        assert!(flight.is_moving(), "the other key of the pair does not stop it");
        flight.release(Axis::Horizontal, Direction::Positive);
        assert!(!flight.is_moving());
    }
}
