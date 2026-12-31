//! Offline-Reverse-Geocoding aus EXIF-GPS-Koordinaten (E-89).
//!
//! Nutzt die eingebettete GeoNames-Städtedatenbank von `reverse_geocoder`
//! komplett ohne Netzwerkzugriff und ohne Rate-Limits (NF-04). Der Index wird
//! beim ersten Foto mit GPS einmalig geladen und danach im Prozess gehalten.

use std::sync::OnceLock;

use reverse_geocoder::ReverseGeocoder;

/// Aufgelöster Ort aus GPS-Koordinaten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeoLocation {
    /// Ortsname aus GeoNames (z. B. "Hamburg", "Rome").
    pub city: String,
    /// ISO-3166-1-Alpha-2-Ländercode (z. B. "DE", "IT").
    pub country_code: String,
}

static GEOCODER: OnceLock<ReverseGeocoder> = OnceLock::new();

/// Maximale Entfernung in Kilometern bis zur nächsten Stadt.
///
/// Verhindert, dass Fotos mitten auf dem Ozean einem 1 000 km entfernten Ort
/// zugeordnet werden.
const MAX_DISTANCE_KM: f64 = 150.0;

/// Löst Dezimalgrad-Koordinaten offline in Stadt + Ländercode auf.
pub fn lookup(lat: f64, lon: f64) -> Option<GeoLocation> {
    if !is_valid_coords(lat, lon) {
        return None;
    }
    let geocoder = GEOCODER.get_or_init(ReverseGeocoder::new);
    let result = geocoder.search((lat, lon));
    let km = haversine_km(lat, lon, result.record.lat, result.record.lon);
    if km > MAX_DISTANCE_KM {
        return None;
    }
    let city = result.record.name.trim();
    let cc = result.record.cc.trim();
    if city.is_empty() || cc.is_empty() {
        return None;
    }
    Some(GeoLocation {
        city: city.to_string(),
        country_code: cc.to_uppercase(),
    })
}

/// Prüft, ob Koordinaten endlich, im gültigen Bereich und nicht (0, 0) sind.
pub fn is_valid_coords(lat: f64, lon: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
        && !(lat.abs() < 1e-6 && lon.abs() < 1e-6)
}

/// Großkreisdistanz in Kilometern (Haversine).
fn haversine_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const R: f64 = 6_371.0;
    let dlat = (lat2 - lat1).to_radians();
    let dlon = (lon2 - lon1).to_radians();
    let a = (dlat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (dlon / 2.0).sin().powi(2);
    2.0 * R * a.sqrt().asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loest_hamburg_und_rom_offline_auf_e_89() {
        let hh = lookup(53.5511, 9.9937).expect("Hamburg muss gefunden werden");
        assert_eq!(hh.country_code, "DE");
        assert!(!hh.city.is_empty(), "Ortsname darf nicht leer sein");

        let rom = lookup(41.8902, 12.4922).expect("Rom muss gefunden werden");
        assert_eq!(rom.country_code, "IT");
        assert!(
            rom.city.contains("Rome") || rom.city.contains("Roma"),
            "war: {}",
            rom.city
        );
    }

    #[test]
    fn verwirft_ungueltige_und_ozean_koordinaten_e_89() {
        assert!(lookup(0.0, 0.0).is_none(), "Null-Insel verwerfen");
        assert!(lookup(95.0, 10.0).is_none());
        assert!(lookup(f64::NAN, 10.0).is_none());
        // Mitten im Pazifik (Point Nemo)
        assert!(lookup(-48.8767, -123.3933).is_none());
    }
}
