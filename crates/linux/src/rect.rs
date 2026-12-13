//! A display's rectangle, which the X11 and Wayland sides both describe their displays with and
//! the occlusion check cuts windows out of.

/// A display's rectangle: root window pixels on X11, the compositor's logical pixels on Wayland.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    fn right(&self) -> i32 {
        self.x + self.w as i32
    }

    fn bottom(&self) -> i32 {
        self.y + self.h as i32
    }

    /// What's left of `self` with `cut` taken out: up to four rectangles.
    pub fn minus(&self, cut: &Rect) -> Vec<Rect> {
        let (l, t) = (cut.x.max(self.x), cut.y.max(self.y));
        let (r, b) = (cut.right().min(self.right()), cut.bottom().min(self.bottom()));
        if l >= r || t >= b {
            return vec![*self];
        }
        let mut out = Vec::new();
        let mut push = |x: i32, y: i32, right: i32, bottom: i32| {
            if right > x && bottom > y {
                out.push(Rect { x, y, w: (right - x) as u32, h: (bottom - y) as u32 });
            }
        };
        // the bands above and below the cut, full width, then left and right of it between them
        push(self.x, self.y, self.right(), t);
        push(self.x, b, self.right(), self.bottom());
        push(self.x, t, l, b);
        push(r, t, self.right(), b);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: u32, h: u32) -> Rect {
        Rect { x, y, w, h }
    }

    fn area(rs: &[Rect]) -> u64 {
        rs.iter().map(|r| r.w as u64 * r.h as u64).sum()
    }

    #[test]
    fn taking_a_rectangle_out_leaves_the_rest_without_overlap() {
        let screen = r(0, 0, 100, 100);
        assert_eq!(screen.minus(&r(200, 0, 10, 10)), vec![screen]);
        assert!(screen.minus(&r(-10, -10, 200, 200)).is_empty());
        let left = screen.minus(&r(25, 25, 50, 50));
        assert_eq!(area(&left), 100 * 100 - 50 * 50);
        // a window half off the screen takes only its part
        assert_eq!(area(&screen.minus(&r(50, -20, 100, 200))), 50 * 100);
    }
}
