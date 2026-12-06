use bevy::prelude::*;

#[derive(Component, Clone, Copy, Debug)]
pub enum Collider {
    Circle { radius: f32 },
    Aabb { half: Vec2 },
}

impl Collider {
    pub fn circle(radius: f32) -> Self {
        Self::Circle { radius }
    }

    pub fn aabb(half: Vec2) -> Self {
        Self::Aabb { half }
    }

    pub fn radius(&self) -> f32 {
        match self {
            Self::Circle { radius } => *radius,
            Self::Aabb { half } => half.length(),
        }
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct StaticCollider(pub Collider);

pub fn segment_circle_toi(a: Vec2, b: Vec2, center: Vec2, radius: f32) -> Option<f32> {
    let offset = a - center;
    let ab = b - a;
    let c = offset.length_squared() - radius * radius;
    if c <= 0.0 {
        return Some(0.0);
    }

    let a = ab.length_squared();
    if a <= f32::EPSILON {
        return None;
    }

    let b = offset.dot(ab);
    let discriminant = b * b - a * c;
    if discriminant < 0.0 {
        return None;
    }

    let t = (-b - discriminant.sqrt()) / a;
    (0.0..=1.0).contains(&t).then_some(t)
}

pub fn circle_aabb_pushout(pos: Vec2, radius: f32, center: Vec2, half: Vec2) -> Option<Vec2> {
    let closest = Vec2::new(
        pos.x.clamp(center.x - half.x, center.x + half.x),
        pos.y.clamp(center.y - half.y, center.y + half.y),
    );
    let delta = pos - closest;
    let dist_sq = delta.length_squared();

    if dist_sq >= radius * radius {
        return None;
    }

    if dist_sq > f32::EPSILON {
        let dist = dist_sq.sqrt();
        return Some(delta / dist * (radius - dist));
    }

    let left = pos.x - (center.x - half.x);
    let right = (center.x + half.x) - pos.x;
    let bottom = pos.y - (center.y - half.y);
    let top = (center.y + half.y) - pos.y;
    let min = left.min(right).min(bottom).min(top);

    if min == left {
        Some(Vec2::new(-(left + radius), 0.0))
    } else if min == right {
        Some(Vec2::new(right + radius, 0.0))
    } else if min == bottom {
        Some(Vec2::new(0.0, -(bottom + radius)))
    } else {
        Some(Vec2::new(0.0, top + radius))
    }
}

pub(crate) fn line_blocked(
    from: Vec2,
    to: Vec2,
    mut obstacles: impl Iterator<Item = (Vec2, Collider)>,
) -> bool {
    obstacles.any(|(position, collider)| match collider {
        Collider::Circle { radius } => segment_circle_toi(from, to, position, radius).is_some(),
        Collider::Aabb { half } => segment_aabb_toi(from, to, position, half).is_some(),
    })
}

pub fn segment_aabb_toi(a: Vec2, b: Vec2, center: Vec2, half: Vec2) -> Option<f32> {
    let min = center - half;
    let max = center + half;
    let d = b - a;
    let mut tmin = 0.0f32;
    let mut tmax = 1.0f32;

    for (origin, dir, lo, hi) in [(a.x, d.x, min.x, max.x), (a.y, d.y, min.y, max.y)] {
        if dir.abs() < f32::EPSILON {
            if origin < lo || origin > hi {
                return None;
            }
        } else {
            let inv = 1.0 / dir;
            let mut t1 = (lo - origin) * inv;
            let mut t2 = (hi - origin) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }

    Some(tmin)
}

pub fn move_circle_with_collisions(
    start: Vec2,
    displacement: Vec2,
    radius: f32,
    obstacles: &[(Vec2, Collider)],
) -> Vec2 {
    let max_step = (radius * 0.5).max(1.0);
    let steps = (displacement.length() / max_step).ceil().max(1.0) as usize;
    let step = displacement / steps as f32;
    let mut position = start;

    for _ in 0..steps {
        position += step;
        for &(center, collider) in obstacles {
            let push = match collider {
                Collider::Circle {
                    radius: obstacle_radius,
                } => circle_circle_pushout(position, radius, center, obstacle_radius),
                Collider::Aabb { half } => circle_aabb_pushout(position, radius, center, half),
            };
            if let Some(push) = push {
                position += push;
            }
        }
    }

    position
}

fn circle_circle_pushout(pos: Vec2, radius: f32, center: Vec2, other_radius: f32) -> Option<Vec2> {
    let delta = pos - center;
    let min_distance = radius + other_radius;
    let distance_sq = delta.length_squared();
    if distance_sq >= min_distance * min_distance {
        return None;
    }
    if distance_sq <= f32::EPSILON {
        return Some(Vec2::X * min_distance);
    }

    let distance = distance_sq.sqrt();
    Some(delta / distance * (min_distance - distance))
}

#[cfg(test)]
#[path = "../tests/unit/collision.rs"]
mod tests;
