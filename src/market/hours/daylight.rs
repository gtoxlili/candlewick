//! Approximate geometric light at a city centre. NOAA fractional-year
//! approximation. No user location, atmospheric model or weather inference.
use super::{DAY, Venue, civil, days_from_civil};
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    pub elevation: f32,
    pub east: f32,
    pub north: f32,
}

impl Sun {
    pub fn at(venue: Venue, utc: i64) -> Self {
        let (lat, lon): (f64, f64) = match venue {
            Venue::Mainland | Venue::Gold => (31.23, 121.47),
            Venue::HongKong => (22.30, 114.17),
            Venue::NewYork => (40.71, -74.01),
        };
        let year = civil(utc).year;
        let start = days_from_civil(year, 1, 1);
        let count = days_from_civil(year + 1, 1, 1) - start;
        let t = (utc - start * DAY) as f64 / DAY as f64;
        let angle = TAU * (t - 0.5) / count as f64;
        let (s1, c1) = angle.sin_cos();
        let (s2, c2) = (angle * 2.).sin_cos();
        let (s3, c3) = (angle * 3.).sin_cos();
        let equation =
            229.18 * (0.000075 + 0.001868 * c1 - 0.032077 * s1 - 0.014615 * c2 - 0.040849 * s2);
        let dec = 0.006918 - 0.399912 * c1 + 0.070257 * s1 - 0.006758 * c2 + 0.000907 * s2
            - 0.002697 * c3
            + 0.00148 * s3;
        let minutes = utc.rem_euclid(DAY) as f64 / 60. + equation + 4. * lon;
        let (sh, ch) = (minutes / 4. - 180.).to_radians().sin_cos();
        let (sl, cl) = lat.to_radians().sin_cos();
        let (sd, cd) = dec.sin_cos();
        Self {
            elevation: (sl * sd + cl * cd * ch).clamp(-1., 1.).asin() as f32,
            east: (-cd * sh) as f32,
            north: (cl * sd - sl * cd * ch) as f32,
        }
    }
}
