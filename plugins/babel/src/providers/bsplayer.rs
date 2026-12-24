use annatarr_plugin_sdk::sidecar::*;

use super::{
    Candidate, ProviderId, USER_AGENT, extract_all_xml_tags, extract_xml_tag, iso639_1_to_2,
    release_token_score, simple_req, xml_escape,
};
use crate::archive::infer_extension;

const ENDPOINT: &str = "https://api.bsplayer-subtitles.com/v1.php";

pub fn build_login_request(id: u32) -> SidecarHttpRequest {
    let body = r#"<?xml version="1.0" encoding="UTF-8"?>
<SOAP-ENV:Envelope xmlns:SOAP-ENV="http://schemas.xmlsoap.org/soap/envelope/" xmlns:ns1="http://api.bsplayer-subtitles.com/v1.php">
<SOAP-ENV:Body><ns1:logIn><username></username><password></password><AppID>BSPlayer v2.72</AppID></ns1:logIn></SOAP-ENV:Body>
</SOAP-ENV:Envelope>"#;
    simple_req(
        id,
        "POST",
        ENDPOINT.into(),
        vec![
            ("Content-Type".into(), "text/xml; charset=utf-8".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        Some(body.as_bytes().to_vec()),
        Vec::new(),
    )
}

pub fn parse_login_token(body: &[u8]) -> Option<String> {
    let xml = std::str::from_utf8(body).ok()?;
    extract_xml_tag(xml, "data")
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

pub fn build_search_request(
    id: u32,
    token: &str,
    target: &SidecarTarget,
    languages: &[String],
) -> Option<SidecarHttpRequest> {
    let hash = target.opensubtitles_hash.as_deref()?;
    let langs_iso2 = languages
        .iter()
        .map(|l| iso639_1_to_2(l))
        .collect::<Vec<_>>()
        .join(",");
    let body = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<SOAP-ENV:Envelope xmlns:SOAP-ENV="http://schemas.xmlsoap.org/soap/envelope/" xmlns:ns1="http://api.bsplayer-subtitles.com/v1.php">
<SOAP-ENV:Body><ns1:searchSubtitles>
<handle>{}</handle>
<movieHash>{}</movieHash>
<movieSize>{}</movieSize>
<languageId>{}</languageId>
<imdbId>*</imdbId>
</ns1:searchSubtitles></SOAP-ENV:Body>
</SOAP-ENV:Envelope>"#,
        xml_escape(token),
        xml_escape(hash),
        target.size_bytes,
        xml_escape(&langs_iso2),
    );
    Some(simple_req(
        id,
        "POST",
        ENDPOINT.into(),
        vec![
            ("Content-Type".into(), "text/xml; charset=utf-8".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        Some(body.into_bytes()),
        Vec::new(),
    ))
}

pub fn parse_search_response(
    body: &[u8],
    video_name: &str,
    languages: &[String],
) -> Vec<Candidate> {
    let Ok(xml) = std::str::from_utf8(body) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in extract_all_xml_tags(xml, "item") {
        let Some(dl) = extract_xml_tag(item, "subDownloadLink")
            .filter(|u| u.starts_with("https://"))
        else {
            continue;
        };
        let lang_code = extract_xml_tag(item, "subLang")
            .unwrap_or("")
            .to_ascii_lowercase();
        let Some(lang) = languages
            .iter()
            .find(|l| iso639_1_to_2(l) == lang_code || l.eq_ignore_ascii_case(&lang_code))
        else {
            continue;
        };
        let name = extract_xml_tag(item, "subName").unwrap_or("");
        let ext = extract_xml_tag(item, "subFormat")
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_else(|| infer_extension(Some(name)));
        out.push(Candidate {
            provider: ProviderId::BsPlayer,
            language: lang.clone(),
            hash_match: true,
            release_score: release_token_score(video_name, name),
            downloads: extract_xml_tag(item, "subRating")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0),
            extension: ext,
            flags: Vec::new(),
            download_url: Some(dl.to_owned()),
            file_id: None,
            direct_content: None,
            session_bearer: None,
            needs_auth_header: false,
        });
    }
    out
}
