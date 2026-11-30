//! Public OSRS stats: official hiscores, plus recent XP gains from Wise Old Man.

pub async fn hiscores(http: &reqwest::Client, name: &str) -> Result<serde_json::Value, String> {
    let res = http
        .get("https://secure.runescape.com/m=hiscore_oldschool/index_lite.json")
        .query(&[("player", name)])
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    if res.status().as_u16() == 404 {
        return Err("Not on the hiscores yet".into());
    }
    if !res.status().is_success() {
        return Err(format!("Hiscores unavailable ({})", res.status()));
    }
    res.json().await.map_err(|e| format!("Bad hiscores response: {e}"))
}

pub async fn gains(http: &reqwest::Client, name: &str) -> Result<serde_json::Value, String> {
    let url = format!(
        "https://api.wiseoldman.net/v2/players/{}/gained?period=week",
        url::form_urlencoded::byte_serialize(name.as_bytes()).collect::<String>()
    );
    let res = http.get(url).send().await.map_err(|e| format!("Network error: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("Wise Old Man has no data ({})", res.status()));
    }
    res.json().await.map_err(|e| format!("Bad response: {e}"))
}
