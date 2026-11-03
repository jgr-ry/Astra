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

/// What the page shows: now, the next hours, the next days and the details,
/// as the phone's weather app lays them out. Temperatures in the unit asked
/// for; wind in km/h (mph with Fahrenheit); times in Unix ms.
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
    #[serde(default)]
    pub feels_like: Option<f64>,
    /// Relative humidity, %.
    #[serde(default)]
    pub humidity: Option<u8>,
    #[serde(default)]
    pub wind: Option<Wind>,
    /// UV index now.
    #[serde(default)]
    pub uv: Option<f64>,
    /// Precipitation this hour, mm.
    #[serde(default)]
    pub precipitation: Option<f64>,
    /// Today's sunrise and sunset, Unix ms.
    #[serde(default)]
    pub sunrise: Option<i64>,
    #[serde(default)]
    pub sunset: Option<i64>,
    /// The next 24 hours from the current one.
    #[serde(default)]
    pub hourly: Vec<Hour>,
    /// Today and the days after (up to 10).
    #[serde(default)]
    pub days: Vec<DayForecast>,
    /// The place's UTC offset, seconds (its clock, not the PC's).
    #[serde(default)]
    pub utc_offset_seconds: i32,
    /// The place's IANA time zone ("Europe/Madrid"), for showing its hours.
    #[serde(default)]
    pub timezone: Option<String>,
    /// Temperatures in °F and wind in mph (Settings › Today): the page says so.
    #[serde(default)]
    pub fahrenheit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    pub code: u8,
    pub high: f64,
    pub low: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wind {
    /// km/h (mph with Fahrenheit).
    pub speed: f64,
    /// Where it blows from, degrees clockwise from north.
    pub direction: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hour {
    /// Start of the hour, Unix ms.
    pub time: i64,
    pub temperature: f64,
    pub code: u8,
    pub is_day: bool,
    /// Probability of precipitation, %.
    pub rain: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DayForecast {
    /// "YYYY-MM-DD" at the place.
    pub date: String,
    pub code: u8,
    pub high: f64,
    pub low: f64,
    /// Highest probability of precipitation that day, %.
    pub rain: Option<u8>,
    pub sunrise: Option<i64>,
    pub sunset: Option<i64>,
}

/// Percent-encodes a query parameter (RFC 3986 unreserved kept).
pub(crate) fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The forecast for a place: now (with the details), hour by hour for two
/// days (the page shows the next 24) and day by day for ten.
pub fn forecast_url(p: &Place, fahrenheit: bool) -> String {
    format!(
        concat!(
            "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}",
            "&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,is_day,wind_speed_10m,wind_direction_10m,uv_index,precipitation",
            "&hourly=temperature_2m,weather_code,is_day,precipitation_probability",
            "&daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset,precipitation_probability_max",
            "&timezone=auto&forecast_days=10&timeformat=unixtime{}"
        ),
        p.latitude,
        p.longitude,
        if fahrenheit {
            "&temperature_unit=fahrenheit&wind_speed_unit=mph"
        } else {
            ""
        }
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
    #[serde(default)]
    hourly: Option<Hourly>,
    #[serde(default)]
    utc_offset_seconds: i32,
    #[serde(default)]
    timezone: Option<String>,
}

#[derive(Deserialize)]
struct Current {
    /// Unix seconds (`timeformat=unixtime`); a missing or ISO time reads as 0.
    #[serde(default, deserialize_with = "lenient_time")]
    time: i64,
    temperature_2m: f64,
    weather_code: u8,
    #[serde(default)]
    is_day: u8,
    apparent_temperature: Option<f64>,
    relative_humidity_2m: Option<f64>,
    wind_speed_10m: Option<f64>,
    wind_direction_10m: Option<f64>,
    uv_index: Option<f64>,
    precipitation: Option<f64>,
}

#[derive(Deserialize)]
struct Daily {
    /// Unix seconds of each day's start (or "YYYY-MM-DD" in an older reply).
    #[serde(default)]
    time: Vec<serde_json::Value>,
    weather_code: Vec<u8>,
    temperature_2m_max: Vec<f64>,
    temperature_2m_min: Vec<f64>,
    #[serde(default)]
    sunrise: Vec<serde_json::Value>,
    #[serde(default)]
    sunset: Vec<serde_json::Value>,
    #[serde(default)]
    precipitation_probability_max: Vec<Option<f64>>,
}

#[derive(Deserialize)]
struct Hourly {
    time: Vec<serde_json::Value>,
    temperature_2m: Vec<Option<f64>>,
    weather_code: Vec<Option<u8>>,
    #[serde(default)]
    is_day: Vec<Option<u8>>,
    #[serde(default)]
    precipitation_probability: Vec<Option<f64>>,
}

/// A time as Open-Meteo gives it: Unix seconds with `timeformat=unixtime`
/// (what we ask for), or a local ISO string in an older or hand-made reply
/// (read with the offset). None when it is neither.
fn time_ms(v: &serde_json::Value, offset_seconds: i32) -> Option<i64> {
    match v {
        serde_json::Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).map(|s| s * 1000),
        serde_json::Value::String(s) => {
            let naive = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M")
                .or_else(|_| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").map(|d| d.and_hms_opt(0, 0, 0).unwrap()))
                .ok()?;
            Some((naive.and_utc().timestamp() - i64::from(offset_seconds)) * 1000)
        }
        _ => None,
    }
}

fn lenient_time<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(time_ms(&v, 0).map(|ms| ms / 1000).unwrap_or(0))
}

/// The date "YYYY-MM-DD" at the place for a Unix ms instant.
fn local_date(ms: i64, offset_seconds: i32) -> String {
    chrono::DateTime::from_timestamp_millis(ms + i64::from(offset_seconds) * 1000)
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

pub fn parse_forecast(json: &str) -> Result<Weather, String> {
    let f: Forecast = serde_json::from_str(json).map_err(|_| "weather".to_string())?;
    let off = f.utc_offset_seconds;
    let day = |i: usize| -> Option<Day> {
        Some(Day {
            code: *f.daily.weather_code.get(i)?,
            high: *f.daily.temperature_2m_max.get(i)?,
            low: *f.daily.temperature_2m_min.get(i)?,
        })
    };
    let today = day(0).ok_or("weather")?;
    let pct = |v: Option<f64>| v.map(|p| p.round().clamp(0.0, 100.0) as u8);
    let days: Vec<DayForecast> = (0..f.daily.weather_code.len().min(10))
        .filter_map(|i| {
            let d = day(i)?;
            Some(DayForecast {
                date: f
                    .daily
                    .time
                    .get(i)
                    .and_then(|t| match t {
                        // By bytes, but never through a character (a reply is not trusted to be ASCII).
                        serde_json::Value::String(s) if s.get(..10).is_some() => s.get(..10).map(str::to_string),
                        other => time_ms(other, off).map(|ms| local_date(ms, off)),
                    })
                    .unwrap_or_default(),
                code: d.code,
                high: d.high,
                low: d.low,
                rain: pct(f.daily.precipitation_probability_max.get(i).copied().flatten()),
                sunrise: f.daily.sunrise.get(i).and_then(|t| time_ms(t, off)),
                sunset: f.daily.sunset.get(i).and_then(|t| time_ms(t, off)),
            })
        })
        .collect();
    // The next 24 hours, from the current hour on.
    let now_ms = f.current.time * 1000;
    let hourly: Vec<Hour> = f
        .hourly
        .as_ref()
        .map(|h| {
            h.time
                .iter()
                .enumerate()
                .filter_map(|(i, t)| {
                    let time = time_ms(t, off)?;
                    // Hours already over are left out (the one now is kept).
                    if now_ms > 0 && time + 3_600_000 <= now_ms {
                        return None;
                    }
                    Some(Hour {
                        time,
                        temperature: (*h.temperature_2m.get(i)?)?,
                        code: (*h.weather_code.get(i)?)?,
                        is_day: h.is_day.get(i).copied().flatten().map(|d| d == 1).unwrap_or(true),
                        rain: pct(h.precipitation_probability.get(i).copied().flatten()),
                    })
                })
                .take(24)
                .collect()
        })
        .unwrap_or_default();
    Ok(Weather {
        temperature: f.current.temperature_2m,
        code: f.current.weather_code,
        is_day: f.current.is_day == 1,
        high: today.high,
        low: today.low,
        tomorrow: day(1),
        feels_like: f.current.apparent_temperature,
        humidity: pct(f.current.relative_humidity_2m),
        wind: match (f.current.wind_speed_10m, f.current.wind_direction_10m) {
            (Some(speed), Some(dir)) => Some(Wind {
                speed,
                direction: (dir.round().rem_euclid(360.0)) as u16,
            }),
            _ => None,
        },
        uv: f.current.uv_index,
        precipitation: f.current.precipitation,
        sunrise: days.first().and_then(|d| d.sunrise),
        sunset: days.first().and_then(|d| d.sunset),
        hourly,
        days,
        utc_offset_seconds: off,
        timezone: f
            .timezone
            .filter(|z| z.len() < 64 && z.chars().all(|c| c.is_ascii_alphanumeric() || "/_+-".contains(c))),
        fahrenheit: false,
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
        assert!(
            u.contains("forecast_days=10")
                && u.contains("timeformat=unixtime")
                && u.contains("&hourly=")
                && u.contains("sunrise")
        );
        assert!(forecast_url(&p, true).ends_with("&temperature_unit=fahrenheit&wind_speed_unit=mph"));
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

    #[test]
    fn the_full_forecast_is_read_with_the_places_clock() {
        // Unix times (what we ask for), a place two hours ahead of UTC.
        let json = r#"{"utc_offset_seconds":7200,"timezone":"Europe/Madrid",
            "current":{"time":1793350800,"temperature_2m":18.4,"apparent_temperature":17.1,"relative_humidity_2m":64.4,"weather_code":3,"is_day":1,
                       "wind_speed_10m":12.3,"wind_direction_10m":247.6,"uv_index":2.35,"precipitation":0.0},
            "hourly":{"time":[1793343600,1793347200,1793350800,1793354400,1793358000],
                      "temperature_2m":[15.0,16.5,18.4,19.2,19.0],"weather_code":[2,2,3,61,61],"is_day":[1,1,1,1,0],
                      "precipitation_probability":[0,5,10,55,80]},
            "daily":{"time":[1793311200,1793397600,1793484000],"weather_code":[3,61,0],
                     "temperature_2m_max":[21.0,17.5,19.9],"temperature_2m_min":[11.2,10.0,9.1],
                     "sunrise":[1793338200,1793424660,1793511120],"sunset":[1793376600,1793462940,1793549280],
                     "precipitation_probability_max":[10,85,null]}}"#;
        let w = parse_forecast(json).unwrap();
        assert_eq!(w.feels_like, Some(17.1));
        assert_eq!(w.humidity, Some(64));
        assert_eq!(
            w.wind,
            Some(Wind {
                speed: 12.3,
                direction: 248
            })
        );
        assert_eq!(w.uv, Some(2.35));
        assert_eq!(w.utc_offset_seconds, 7200);
        assert_eq!(w.timezone.as_deref(), Some("Europe/Madrid"));
        // Hours from the current one on (the one before is dropped), with their rain.
        assert_eq!(w.hourly.len(), 3);
        assert_eq!(w.hourly[0].time, 1793350800 * 1000);
        assert_eq!(w.hourly[1].rain, Some(55));
        assert!(!w.hourly[2].is_day);
        // Days: the date at the place, sunrise and sunset in Unix ms, rain when known.
        assert_eq!(w.days.len(), 3);
        assert_eq!(w.days[0].date, "2026-10-30");
        assert_eq!(w.days[1].rain, Some(85));
        assert_eq!(w.days[2].rain, None);
        assert_eq!(w.sunrise, Some(1793338200 * 1000));
        assert_eq!(w.sunset, w.days[0].sunset);
        // The old two-day reply (ISO times) still reads, with nothing extra.
        let old = parse_forecast(r#"{"current":{"time":"2026-10-08T16:00","temperature_2m":24.3,"weather_code":2,"is_day":1},
            "daily":{"time":["2026-10-08","2026-10-09"],"weather_code":[2,61],"temperature_2m_max":[27.1,22.0],"temperature_2m_min":[15.2,14.8]}}"#).unwrap();
        assert_eq!(old.days.len(), 2);
        assert_eq!(old.days[1].date, "2026-10-09");
        assert!(old.hourly.is_empty() && old.wind.is_none() && old.sunrise.is_none());
    }

    #[test]
    fn a_day_with_a_character_across_its_tenth_byte_does_not_panic() {
        // "2026-10-0é…": byte 10 falls inside "é"; slicing there used to panic
        // and end the Today service (weather, calendars, event reminders).
        let w = parse_forecast(
            r#"{"current":{"time":"2026-10-08T16:00","temperature_2m":24.3,"weather_code":2,"is_day":1},
            "daily":{"time":["2026-10-0é8","2026-10-09"],"weather_code":[2,61],"temperature_2m_max":[27.1,22.0],"temperature_2m_min":[15.2,14.8]}}"#,
        )
        .unwrap();
        assert_eq!(w.days[1].date, "2026-10-09");
        assert_eq!(w.days[0].date, "");
    }
}
