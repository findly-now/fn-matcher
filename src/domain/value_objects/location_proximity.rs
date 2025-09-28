use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocationProximity {
    pub distance_meters: f64,
    pub radius_overlap: f64,
    pub proximity_score: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
    pub radius_meters: Option<f64>,
}

impl LocationProximity {
    pub fn calculate(location1: &Location, location2: &Location) -> Self {
        let distance_meters = haversine_distance(location1, location2);

        let radius1 = location1.radius_meters.unwrap_or(1000.0);
        let radius2 = location2.radius_meters.unwrap_or(1000.0);

        let radius_overlap = calculate_radius_overlap(distance_meters, radius1, radius2);
        let proximity_score = calculate_proximity_score(distance_meters, radius1, radius2);

        Self {
            distance_meters,
            radius_overlap,
            proximity_score,
        }
    }

    pub fn is_within_radius(&self) -> bool {
        self.radius_overlap > 0.0
    }

    pub fn is_close_proximity(&self) -> bool {
        self.distance_meters < 500.0 // Within 500 meters
    }

    pub fn is_same_area(&self) -> bool {
        self.distance_meters < 100.0 // Within 100 meters
    }

    pub fn proximity_level(&self) -> ProximityLevel {
        match self.distance_meters {
            d if d < 100.0 => ProximityLevel::VeryClose,
            d if d < 500.0 => ProximityLevel::Close,
            d if d < 1000.0 => ProximityLevel::Nearby,
            d if d < 5000.0 => ProximityLevel::SameArea,
            _ => ProximityLevel::Distant,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProximityLevel {
    VeryClose, // < 100m
    Close,     // < 500m
    Nearby,    // < 1km
    SameArea,  // < 5km
    Distant,   // > 5km
}

impl fmt::Display for ProximityLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProximityLevel::VeryClose => write!(f, "Very Close"),
            ProximityLevel::Close => write!(f, "Close"),
            ProximityLevel::Nearby => write!(f, "Nearby"),
            ProximityLevel::SameArea => write!(f, "Same Area"),
            ProximityLevel::Distant => write!(f, "Distant"),
        }
    }
}

// Haversine formula to calculate distance between two coordinates
fn haversine_distance(loc1: &Location, loc2: &Location) -> f64 {
    const EARTH_RADIUS_M: f64 = 6_371_000.0; // Earth radius in meters

    let lat1_rad = loc1.latitude.to_radians();
    let lat2_rad = loc2.latitude.to_radians();
    let delta_lat = (loc2.latitude - loc1.latitude).to_radians();
    let delta_lon = (loc2.longitude - loc1.longitude).to_radians();

    let a = (delta_lat / 2.0).sin().powi(2)
        + lat1_rad.cos() * lat2_rad.cos() * (delta_lon / 2.0).sin().powi(2);

    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());

    EARTH_RADIUS_M * c
}

// Calculate how much the radius circles overlap
fn calculate_radius_overlap(distance: f64, radius1: f64, radius2: f64) -> f64 {
    let total_radius = radius1 + radius2;
    if distance >= total_radius {
        0.0 // No overlap
    } else {
        ((total_radius - distance) / total_radius).min(1.0).max(0.0)
    }
}

// Calculate proximity score based on distance and radii
fn calculate_proximity_score(distance: f64, radius1: f64, radius2: f64) -> f64 {
    let max_radius = radius1.max(radius2);
    let normalized_distance = distance / max_radius;

    // Exponential decay: closer items get much higher scores
    (-normalized_distance / 2.0).exp().min(1.0).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_same_location() {
        let loc1 = Location {
            latitude: 40.7829,
            longitude: -73.9654,
            radius_meters: Some(1000.0),
        };
        let loc2 = Location {
            latitude: 40.7829,
            longitude: -73.9654,
            radius_meters: Some(1000.0),
        };

        let proximity = LocationProximity::calculate(&loc1, &loc2);
        assert!(proximity.distance_meters < 1.0);
        assert!(proximity.is_same_area());
        assert_eq!(proximity.proximity_level(), ProximityLevel::VeryClose);
    }

    #[test]
    fn test_close_locations() {
        let loc1 = Location {
            latitude: 40.7829,
            longitude: -73.9654,
            radius_meters: Some(1000.0),
        };
        let loc2 = Location {
            latitude: 40.7839, // About 111m north
            longitude: -73.9654,
            radius_meters: Some(1000.0),
        };

        let proximity = LocationProximity::calculate(&loc1, &loc2);
        assert!(proximity.distance_meters > 100.0);
        assert!(proximity.distance_meters < 200.0);
        assert!(proximity.is_close_proximity());
        assert!(proximity.is_within_radius());
    }

    #[test]
    fn test_distant_locations() {
        let loc1 = Location {
            latitude: 40.7829,
            longitude: -73.9654,
            radius_meters: Some(1000.0),
        };
        let loc2 = Location {
            latitude: 40.8829, // About 11km north
            longitude: -73.9654,
            radius_meters: Some(1000.0),
        };

        let proximity = LocationProximity::calculate(&loc1, &loc2);
        assert!(proximity.distance_meters > 10000.0);
        assert!(!proximity.is_within_radius());
        assert_eq!(proximity.proximity_level(), ProximityLevel::Distant);
    }
}