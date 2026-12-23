//! The one place where the two games' axes meet. Both use metres and are right-handed; GTA is Z-up, the
//! library is Y-up. GTA (x, y, z) = library (x, z, -y), a rotation, so triangle winding stays as it is.
use glam::{Mat4, Quat, Vec3, Vec4};

pub fn to_tf(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.z, -v.y)
}
pub fn to_gta(v: Vec3) -> Vec3 {
    Vec3::new(v.x, -v.z, v.y)
}
/// Library axes to GTA axes, as a matrix.
pub fn basis() -> Mat4 {
    Mat4::from_cols(Vec4::X, Vec4::Z, -Vec4::Y, Vec4::W)
}
/// A library transform of a model whose vertices were converted with `to_gta`.
pub fn matrix_to_gta(m: Mat4) -> Mat4 {
    basis() * m * basis().transpose()
}
/// GTA's heading (degrees, 0 = north = +Y, counter-clockwise) to the library's (radians about +Y, 0 = +Z).
pub fn heading_to_tf(degrees: f32) -> f32 {
    wrap(degrees.to_radians() + std::f32::consts::PI)
}
pub fn heading_to_gta(radians: f32) -> f32 {
    (radians - std::f32::consts::PI).to_degrees().rem_euclid(360.)
}
pub fn wrap(a: f32) -> f32 {
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}
/// The turn of a GTA vehicle (it looks along its +Y, up is +Z) as the library's (along +Z, up is +Y).
pub fn vehicle_to_tf(q: Quat) -> Quat {
    let axes = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    (axes * q * axes.inverse() * Quat::from_rotation_y(std::f32::consts::PI)).normalize()
}
/// And back.
pub fn vehicle_to_gta(q: Quat) -> Quat {
    let axes = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    (axes.inverse() * q * Quat::from_rotation_y(-std::f32::consts::PI) * axes).normalize()
}
/// The library heading of a body rotation.
pub fn heading_of(rotation: Quat) -> f32 {
    let f = rotation * Vec3::Z;
    f.x.atan2(f.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_go_there_and_back_and_handedness_holds() {
        let p = Vec3::new(1200.5, -480.25, 32.);
        assert_eq!(to_gta(to_tf(p)), p);
        assert_eq!(to_tf(to_gta(p)), p);
        assert_eq!(to_tf(Vec3::Z), Vec3::Y);
        assert_eq!(to_tf(Vec3::X).cross(to_tf(Vec3::Y)), to_tf(Vec3::Z));
        assert!(basis().transform_point3(to_tf(p)).abs_diff_eq(p, 1e-4));
    }
    #[test]
    fn headings_agree_with_directions_both_ways() {
        // GTA: heading h looks along (-sin h, cos h).
        for h in [0., 45., 90., 179., 181., 270., 359.] {
            let r: f32 = f32::to_radians(h);
            let gta = Vec3::new(-r.sin(), r.cos(), 0.);
            let tf = heading_to_tf(h);
            let library = Vec3::new(tf.sin(), 0., tf.cos());
            assert!(to_gta(library).abs_diff_eq(gta, 1e-5), "{h}: {} is not {gta}", to_gta(library));
            assert!((heading_to_gta(tf) - h).abs() < 1e-2, "{h}");
            assert!((wrap(heading_of(Quat::from_rotation_y(tf)) - tf)).abs() < 1e-5);
        }
    }
    #[test]
    fn a_vehicle_keeps_its_front_and_its_top() {
        for q in [Quat::IDENTITY, Quat::from_rotation_z(1.2), Quat::from_euler(glam::EulerRot::ZXY, -2., 0.3, 0.2)] {
            let v = vehicle_to_tf(q);
            assert!(to_gta(v * Vec3::Z).abs_diff_eq(q * Vec3::Y, 1e-5));
            assert!(to_gta(v * Vec3::Y).abs_diff_eq(q * Vec3::Z, 1e-5));
            assert!(vehicle_to_gta(v).angle_between(q) < 1e-3);
        }
    }
    #[test]
    fn a_triangle_keeps_its_outside() {
        // Ground seen from above in GTA.
        let t = [Vec3::ZERO, Vec3::X, Vec3::Y];
        assert!((t[1] - t[0]).cross(t[2] - t[0]).z > 0.);
        let u = t.map(to_tf);
        assert!((u[1] - u[0]).cross(u[2] - u[0]).y > 0.);
    }
    #[test]
    fn a_converted_model_under_a_converted_matrix_lands_on_the_converted_point() {
        let m = Mat4::from_rotation_translation(Quat::from_euler(glam::EulerRot::YXZ, 0.7, -0.4, 1.1), Vec3::new(5., 9., -30.));
        let v = Vec3::new(0.3, 1.2, -0.8);
        let expected = to_gta(m.transform_point3(v));
        assert!(matrix_to_gta(m).transform_point3(to_gta(v)).abs_diff_eq(expected, 1e-4));
    }
}
