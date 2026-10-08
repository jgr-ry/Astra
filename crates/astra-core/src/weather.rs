//! The weather on the Today page (ADR 0015), from Open-Meteo: free for
//! non-commercial use, no key, and its data must be credited ("Weather data by
//! Open-Meteo.com", CC BY 4.0) next to it. Only the coordinates of the city the
//! user picked are sent — never the PC's location. Pure: URLs and parsing,
//! tested here; the app does the requests.

use serde::{Deserialize, Serialize};

/// A place the user picked in Settings (from Open-Meteo's geocoding).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub name: String,
    /// Region (province, state).
    pub admin: Option<String>,
    pub country: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
}

/// What the page shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Weather {
    pub temperature: f64,
    /// WMO weather code.
    pub code: u8,
    pub is_day: bool,
    pub high: f64,
    pub low: f64,
    /// Tomorrow's code, high and low.
    pub tomorrow: Option<Day>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    pub code: u8,
    pub high: f64,
    pub low: f64,
}

/// Percent-encodes a query parameter (RFC 3986 unreserved kept).
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The forecast for a place: now, and today's and tomorrow's highs and lows.
pub fn forecast_url(p: &Place, fahrenheit: bool) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=2{}",
        p.latitude,
        p.longitude,
        if fahrenheit { "&temperature_unit=fahrenheit" } else { "" }
    )
}

/// Places whose name starts with `query`, named in `language` ("es", "en").
pub fn search_url(query: &str, language: &str) -> String {
    let lang: String = language.chars().take_while(|c| c.is_ascii_alphabetic()).take(2).collect();
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=6&language={}&format=json",
        encode(query.trim()),
        if lang.is_empty() {
            "en".to_string()
        } else {
            lang.to_ascii_lowercase()
        }
    )
}

#[derive(Deserialize)]
struct Forecast {
    current: Current,
    daily: Daily,
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: f64,
    weather_code: u8,
    #[serde(default)]
    is_day: u8,
}

#[derive(Deserialize)]
struct Daily {
    weather_code: Vec<u8>,
    temperature_2m_max: Vec<f64>,
    temperature_2m_min: Vec<f64>,
}

pub fn parse_forecast(json: &str) -> Result<Weather, String> {
    let f: Forecast = serde_json::from_str(json).map_err(|_| "weather".to_string())?;
    let day = |i: usize| -> Option<Day> {
        Some(Day {
            code: *f.daily.weather_code.get(i)?,
            high: *f.daily.temperature_2m_max.get(i)?,
            low: *f.daily.temperature_2m_min.get(i)?,
        })
    };
    let today = day(0).ok_or("weather")?;
    Ok(Weather {
        temperature: f.current.temperature_2m,
        code: f.current.weather_code,
        is_day: f.current.is_day == 1,
        high: today.high,
        low: today.low,
        tomorrow: day(1),
    })
}

#[derive(Deserialize)]
struct Search {
    #[serde(default)]
    results: Vec<Found>,
}

#[derive(Deserialize)]
struct Found {
    name: String,
    latitude: f64,
    longitude: f64,
    admin1: Option<String>,
    country: Option<String>,
}

pub fn parse_places(json: &str) -> Result<Vec<Place>, String> {
    let s: Search = serde_json::from_str(json).map_err(|_| "weather".to_string())?;
    Ok(s.results
        .into_iter()
        .filter(|f| f.latitude.is_finite() && f.longitude.is_finite())
        .map(|f| Place {
            name: f.name,
            admin: f.admin1,
            country: f.country,
            latitude: f.latitude,
            longitude: f.longitude,
        })
        .collect())
}

/// The look of a WMO code (Open-Meteo's table): what the page draws and says.
pub fn kind(code: u8) -> &'static str {
    match code {
        0 => "clear",
        1 | 2 => "partly",
        3 => "cloudy",
        45 | 48 => "fog",
        51..=57 => "drizzle",
        61..=67 => "rain",
        71..=77 => "snow",
        80..=82 => "showers",
        85 | 86 => "snow",
        95..=99 => "storm",
        _ => "cloudy",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_carry_only_the_place_and_units() {
        let p = Place {
            name: "Sevilla".into(),
            admin: Some("Andalucía".into()),
            country: Some("España".into()),
            latitude: 37.38283,
            longitude: -5.97317,
        };
        let u = forecast_url(&p, false);
        assert!(u.starts_with("https://api.open-meteo.com/v1/forecast?latitude=37.3828&longitude=-5.9732&"));
        assert!(!u.contains("fahrenheit"));
        assert!(forecast_url(&p, true).ends_with("&temperature_unit=fahrenheit"));
        assert_eq!(
            search_url(" São Paulo&x=1 ", "es-ES"),
            "https://geocoding-api.open-meteo.com/v1/search?name=S%C3%A3o%20Paulo%26x%3D1&count=6&language=es&format=json"
        );
    }

    #[test]
    fn a_forecast_and_places_are_read() {
        let json = r#"{"latitude":37.4,"current":{"time":"2026-10-08T16:00","temperature_2m":24.3,"weather_code":2,"is_day":1},
            "daily":{"time":["2026-10-08","2026-10-09"],"weather_code":[2,61],"temperature_2m_max":[27.1,22.0],"temperature_2m_min":[15.2,14.8]}}"#;
        let w = parse_forecast(json).unwrap();
        assert_eq!(w.code, 2);
        assert!(w.is_day);
        assert_eq!((w.high, w.low), (27.1, 15.2));
        assert_eq!(w.tomorrow.unwrap().code, 61);
        assert!(parse_forecast("{}").is_err());
        let places = parse_places(
            r#"{"results":[{"name":"Sevilla","latitude":37.38,"longitude":-5.97,"admin1":"Andalucía","country":"España"}]}"#,
        )
        .unwrap();
        assert_eq!(places[0].country.as_deref(), Some("España"));
        assert!(parse_places(r#"{"generationtime_ms":0.1}"#).unwrap().is_empty());
        assert_eq!(kind(0), "clear");
        assert_eq!(kind(63), "rain");
        assert_eq!(kind(96), "storm");
    }
}
