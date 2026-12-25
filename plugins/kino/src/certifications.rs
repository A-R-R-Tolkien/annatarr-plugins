use std::fmt;

use serde::Deserialize;

macro_rules! define_cert_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident {
            $(
                $variant:ident => $canonical:literal $(| $alias:literal)*
            ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq)]
        $vis enum $name {
            $($variant,)+
            Other(String),
        }

        impl $name {
            pub fn parse(raw: &str) -> Self {
                let trimmed = raw.trim();
                $(
                    if trimmed == $canonical
                        || trimmed.eq_ignore_ascii_case($canonical)
                        $(
                            || trimmed == $alias
                            || trimmed.eq_ignore_ascii_case($alias)
                        )*
                    {
                        return Self::$variant;
                    }
                )+
                Self::Other(trimmed.to_owned())
            }

            pub fn as_str(&self) -> &str {
                match self {
                    $(Self::$variant => $canonical,)+
                    Self::Other(s) => s.as_str(),
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

// --- The 20 countries from api.radarr.video ---

define_cert_enum! {
    /// Australia — Australian Classification Board (ACB).
    pub enum AuCertification {
        E => "E",
        G => "G",
        Pg => "PG",
        M => "M",
        Ma15Plus => "MA15+" | "MA 15+",
        R18Plus => "R18+" | "R 18+",
        X18Plus => "X18+" | "X 18+",
        Rc => "RC",
        Ctc => "CTC",
    }
}

define_cert_enum! {
    /// Brazil — Classificação Indicativa (ClassInd).
    pub enum BrCertification {
        L => "L",
        Age10 => "10",
        Age12 => "12",
        Age14 => "14",
        Age16 => "16",
        Age18 => "18",
    }
}

define_cert_enum! {
    /// Canada — Canadian Home Video Rating System (CHVRS).
    pub enum CaCertification {
        G => "G",
        Pg => "PG",
        Age14A => "14A",
        Age18A => "18A",
        R => "R",
        A => "A",
        Age13Plus => "13+",
        Age16Plus => "16+",
        Age18Plus => "18+",
    }
}

define_cert_enum! {
    /// Switzerland — Commission nationale du film et de la protection des mineurs (CNFC).
    pub enum ChCertification {
        Age0 => "0",
        Age6 => "6",
        Age8 => "8",
        Age10 => "10",
        Age12 => "12",
        Age14 => "14",
        Age16 => "16",
        Age18 => "18",
    }
}

define_cert_enum! {
    /// Czech Republic.
    pub enum CzCertification {
        U => "U",
        Age12 => "12" | "12+",
        Age15 => "15" | "15+",
        Age18 => "18" | "18+",
    }
}

define_cert_enum! {
    /// Germany — Freiwillige Selbstkontrolle der Filmwirtschaft (FSK).
    pub enum DeCertification {
        Age0 => "0",
        Age6 => "6",
        Age12 => "12",
        Age16 => "16",
        Age18 => "18",
    }
}

define_cert_enum! {
    /// Denmark — Medierådet for Børn og Unge.
    pub enum DkCertification {
        A => "A",
        Age7 => "7",
        Age11 => "11",
        Age15 => "15",
        F => "F",
    }
}

define_cert_enum! {
    /// Spain — Instituto de la Cinematografía y de las Artes Audiovisuales (ICAA).
    pub enum EsCertification {
        Apta => "APTA" | "A",
        Age7 => "7",
        Age12 => "12",
        Age16 => "16",
        Age18 => "18",
        X => "X",
        I => "i",
    }
}

define_cert_enum! {
    /// Finland — Kansallinen audiovisuaalinen instituutti (KAVI).
    pub enum FiCertification {
        S => "S",
        K7 => "K-7" | "7",
        K12 => "K-12" | "12",
        K16 => "K-16" | "16",
        K18 => "K-18" | "18",
        Kk => "KK",
    }
}

define_cert_enum! {
    /// France — Centre national du cinéma et de l'image animée (CNC).
    pub enum FrCertification {
        U => "U",
        Tp => "TP",
        Age10 => "10",
        Age12 => "12",
        Age16 => "16",
        Age18 => "18",
    }
}

define_cert_enum! {
    /// United Kingdom — British Board of Film Classification (BBFC).
    pub enum GbCertification {
        U => "U",
        Pg => "PG",
        Age12A => "12A",
        Age12 => "12",
        Age15 => "15",
        Age18 => "18",
        R18 => "R18",
    }
}

define_cert_enum! {
    /// Greece — Greek film classification (supports both Latin `K` and Greek `Κ`).
    pub enum GrCertification {
        K => "K" | "Κ",
        K8 => "K-8" | "Κ-8",
        K12 => "K-12" | "Κ-12",
        K13 => "K-13" | "Κ-13",
        K15 => "K-15" | "Κ-15",
        K16 => "K-16" | "Κ-16",
        K17 => "K-17" | "Κ-17",
        K18 => "K-18" | "Κ-18",
    }
}

define_cert_enum! {
    /// Hungary — Nemzeti Média- és Hírközlési Hatóság (NMHH).
    pub enum HuCertification {
        Kn => "KN",
        Age6 => "6",
        Age12 => "12",
        Age16 => "16",
        Age18 => "18",
        X => "X",
    }
}

define_cert_enum! {
    /// Ireland — Irish Film Classification Office (IFCO).
    pub enum IeCertification {
        G => "G",
        Pg => "PG",
        Age12A => "12A",
        Age12 => "12",
        Age15A => "15A",
        Age15 => "15",
        Age16 => "16",
        Age18 => "18",
    }
}

define_cert_enum! {
    /// Netherlands — Kijkwijzer.
    pub enum NlCertification {
        Al => "AL",
        Age6 => "6",
        Age9 => "9",
        Age12 => "12",
        Age14 => "14",
        Age16 => "16",
        Age18 => "18",
        Mg6 => "MG6",
    }
}

define_cert_enum! {
    /// Norway — Medietilsynet.
    pub enum NoCertification {
        A => "A",
        Age6 => "6",
        Age9 => "9",
        Age12 => "12",
        Age15 => "15",
        Age18 => "18",
    }
}

define_cert_enum! {
    /// Poland.
    pub enum PlCertification {
        Al => "AL",
        Age0 => "0",
        Age7 => "7",
        Age12 => "12",
        Age15 => "15",
        Age16 => "16",
        Age18 => "18",
    }
}

define_cert_enum! {
    /// Portugal — Inspeção-Geral das Atividades Culturais (IGAC).
    pub enum PtCertification {
        T => "T",
        M3 => "M/3",
        M4 => "M/4",
        M6 => "M/6",
        M12 => "M/12",
        M14 => "M/14",
        M16 => "M/16",
        M18 => "M/18",
        P => "P",
    }
}

define_cert_enum! {
    /// Sweden — Statens medieråd.
    pub enum SeCertification {
        Btl => "Btl",
        Age7 => "7",
        Age11 => "11",
        Age15 => "15",
    }
}

define_cert_enum! {
    /// United States — Motion Picture Association (MPA).
    pub enum UsCertification {
        G => "G",
        Pg => "PG",
        Pg13 => "PG-13",
        R => "R",
        Nc17 => "NC-17",
        Nr => "NR",
    }
}

// --- Additional major TMDB certification countries ---

define_cert_enum! {
    /// Argentina — Instituto Nacional de Cine y Artes Audiovisuales (INCAA).
    pub enum ArCertification {
        Atp => "ATP",
        Age13 => "+13" | "13",
        Age16 => "+16" | "16",
        Age18 => "+18" | "18",
        C => "C",
    }
}

define_cert_enum! {
    /// Austria — Jugendmedienkommission (JMK).
    pub enum AtCertification {
        Age0 => "0",
        Age6 => "6",
        Age8 => "8",
        Age10 => "10",
        Age12 => "12",
        Age14 => "14",
        Age16 => "16",
    }
}

define_cert_enum! {
    /// Belgium — Cinecheck.
    pub enum BeCertification {
        Al => "AL",
        Age6 => "6",
        Age9 => "9",
        Age12 => "12",
        Age14 => "14",
        Age16 => "16",
        Age18 => "18",
    }
}

define_cert_enum! {
    /// Bulgaria.
    pub enum BgCertification {
        A => "A",
        B => "B",
        C => "C",
        D => "D",
        X => "X",
    }
}

define_cert_enum! {
    /// Hong Kong.
    pub enum HkCertification {
        I => "I",
        Iia => "IIA",
        Iib => "IIB",
        Iii => "III",
    }
}

define_cert_enum! {
    /// Indonesia — Lembaga Sensor Film (LSF).
    pub enum IdCertification {
        Su => "SU",
        Age13Plus => "13+",
        Age17Plus => "17+",
        Age21Plus => "21+",
    }
}

define_cert_enum! {
    /// Israel.
    pub enum IlCertification {
        All => "All",
        Age12 => "12",
        Age14 => "14",
        Age16 => "16",
        Age18 => "18",
    }
}

define_cert_enum! {
    /// India — Central Board of Film Certification (CBFC).
    pub enum InCertification {
        U => "U",
        Ua => "U/A" | "UA",
        Ua7Plus => "UA 7+" | "U/A 7+",
        Ua13Plus => "UA 13+" | "U/A 13+",
        Ua16Plus => "UA 16+" | "U/A 16+",
        A => "A",
        S => "S",
    }
}

define_cert_enum! {
    /// Italy — Ministero della Cultura (MiC).
    pub enum ItCertification {
        T => "T",
        Age6Plus => "6+",
        Vm14 => "VM14" | "14+",
        Vm18 => "VM18" | "18+",
    }
}

define_cert_enum! {
    /// Japan — Film Classification and Rating Organization (Eirin).
    pub enum JpCertification {
        G => "G",
        Pg12 => "PG12" | "PG-12",
        R15Plus => "R15+" | "R-15",
        R18Plus => "R18+" | "R-18",
    }
}

define_cert_enum! {
    /// South Korea — Korea Media Rating Board (KMRB).
    pub enum KrCertification {
        All => "ALL" | "All",
        Age12 => "12",
        Age15 => "15",
        Age18 => "18",
        Age19 => "19",
        Restricted => "Restricted",
    }
}

define_cert_enum! {
    /// Mexico — Dirección General de Radio, Televisión y Cinematografía (RTC).
    pub enum MxCertification {
        Aa => "AA",
        A => "A",
        B => "B",
        B15 => "B-15" | "B15",
        C => "C",
        D => "D",
    }
}

define_cert_enum! {
    /// Malaysia — Lembaga Penapis Filem (LPF).
    pub enum MyCertification {
        U => "U",
        P12 => "P12",
        P13 => "P13",
        Age13 => "13",
        Age16 => "16",
        Age18 => "18",
        Age18Sg => "18SG",
        Age18Sx => "18SX",
        Age18Pa => "18PA",
        Age18Pl => "18PL",
    }
}

define_cert_enum! {
    /// New Zealand — Office of Film and Literature Classification (OFLC).
    pub enum NzCertification {
        G => "G",
        Pg => "PG",
        M => "M",
        R13 => "R13",
        R15 => "R15",
        R16 => "R16",
        R18 => "R18",
        Rp13 => "RP13",
        Rp16 => "RP16",
        Rp18 => "RP18",
    }
}

define_cert_enum! {
    /// Philippines — Movie and Television Review and Classification Board (MTRCB).
    pub enum PhCertification {
        G => "G",
        Pg => "PG",
        R13 => "R-13",
        R16 => "R-16",
        R18 => "R-18",
        X => "X",
    }
}

define_cert_enum! {
    /// Romania — Centrul Național al Cinematografiei (CNC).
    pub enum RoCertification {
        Ag => "A.G." | "AG",
        Ap12 => "A.P.12" | "AP-12",
        N15 => "N-15",
        Im18 => "I.M.18" | "IM-18",
        Im18Xxx => "I.M.18-XXX" | "IM-18-XXX",
    }
}

define_cert_enum! {
    /// Russia.
    pub enum RuCertification {
        Age0Plus => "0+",
        Age6Plus => "6+",
        Age12Plus => "12+",
        Age16Plus => "16+",
        Age18Plus => "18+",
    }
}

define_cert_enum! {
    /// Singapore — Infocomm Media Development Authority (IMDA).
    pub enum SgCertification {
        G => "G",
        Pg => "PG",
        Pg13 => "PG13" | "PG-13",
        Nc16 => "NC16" | "NC-16",
        M18 => "M18",
        R21 => "R21",
    }
}

define_cert_enum! {
    /// Slovakia.
    pub enum SkCertification {
        U => "U",
        Age7 => "7",
        Age12 => "12",
        Age15 => "15",
        Age18 => "18",
    }
}

define_cert_enum! {
    /// Thailand.
    pub enum ThCertification {
        P => "P",
        G => "G",
        Age13 => "13",
        Age15 => "15",
        Age18 => "18",
        Age20 => "20",
        Banned => "Banned",
    }
}

define_cert_enum! {
    /// Turkey.
    pub enum TrCertification {
        General => "Genel İzleyici" | "G",
        Age6Plus => "6+",
        Age7Plus => "7+",
        Age10Plus => "10+",
        Age13Plus => "13+",
        Age16Plus => "16+",
        Age18Plus => "18+",
    }
}

define_cert_enum! {
    /// Taiwan.
    pub enum TwCertification {
        Age0Plus => "0+",
        Age6Plus => "6+",
        Age12Plus => "12+",
        Age15Plus => "15+",
        Age18Plus => "18+",
    }
}

define_cert_enum! {
    /// Ukraine.
    pub enum UaCertification {
        Age0 => "0",
        Age12 => "12",
        Age16 => "16",
        Age18 => "18",
        Age21 => "21",
    }
}

define_cert_enum! {
    /// South Africa — Film and Publication Board (FPB).
    pub enum ZaCertification {
        A => "A",
        Pg => "PG",
        Age7To9Pg => "7-9PG",
        Age10To12Pg => "10-12PG",
        Age13 => "13",
        Age16 => "16",
        Age18 => "18",
        X18 => "X18",
        Xx => "XX",
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawCertification {
    #[serde(default, alias = "country")]
    country: Option<String>,
    #[serde(default, alias = "certification")]
    certification: Option<String>,
}

/// Movie age/content certification paired with its country's rating system.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(from = "RawCertification")]
pub enum MovieCertification {
    AU(AuCertification),
    BR(BrCertification),
    CA(CaCertification),
    CH(ChCertification),
    CZ(CzCertification),
    DE(DeCertification),
    DK(DkCertification),
    ES(EsCertification),
    FI(FiCertification),
    FR(FrCertification),
    GB(GbCertification),
    GR(GrCertification),
    HU(HuCertification),
    IE(IeCertification),
    NL(NlCertification),
    NO(NoCertification),
    PL(PlCertification),
    PT(PtCertification),
    SE(SeCertification),
    US(UsCertification),
    AR(ArCertification),
    AT(AtCertification),
    BE(BeCertification),
    BG(BgCertification),
    HK(HkCertification),
    ID(IdCertification),
    IL(IlCertification),
    IN(InCertification),
    IT(ItCertification),
    JP(JpCertification),
    KR(KrCertification),
    MX(MxCertification),
    MY(MyCertification),
    NZ(NzCertification),
    PH(PhCertification),
    RO(RoCertification),
    RU(RuCertification),
    SG(SgCertification),
    SK(SkCertification),
    TH(ThCertification),
    TR(TrCertification),
    TW(TwCertification),
    UA(UaCertification),
    ZA(ZaCertification),
    Other {
        country: String,
        certification: String,
    },
}

impl From<RawCertification> for MovieCertification {
    fn from(raw: RawCertification) -> Self {
        Self::parse(
            raw.country.as_deref().unwrap_or_default(),
            raw.certification.as_deref().unwrap_or_default(),
        )
    }
}

impl MovieCertification {
    /// Parses a country code and raw certification string into a typed certification.
    pub fn parse(country: &str, certification: &str) -> Self {
        let country = country.trim().to_ascii_uppercase();
        let cert = certification.trim();
        match country.as_str() {
            "AU" => Self::AU(AuCertification::parse(cert)),
            "BR" => Self::BR(BrCertification::parse(cert)),
            "CA" => Self::CA(CaCertification::parse(cert)),
            "CH" => Self::CH(ChCertification::parse(cert)),
            "CZ" => Self::CZ(CzCertification::parse(cert)),
            "DE" => Self::DE(DeCertification::parse(cert)),
            "DK" => Self::DK(DkCertification::parse(cert)),
            "ES" => Self::ES(EsCertification::parse(cert)),
            "FI" => Self::FI(FiCertification::parse(cert)),
            "FR" => Self::FR(FrCertification::parse(cert)),
            "GB" => Self::GB(GbCertification::parse(cert)),
            "GR" => Self::GR(GrCertification::parse(cert)),
            "HU" => Self::HU(HuCertification::parse(cert)),
            "IE" => Self::IE(IeCertification::parse(cert)),
            "NL" => Self::NL(NlCertification::parse(cert)),
            "NO" => Self::NO(NoCertification::parse(cert)),
            "PL" => Self::PL(PlCertification::parse(cert)),
            "PT" => Self::PT(PtCertification::parse(cert)),
            "SE" => Self::SE(SeCertification::parse(cert)),
            "US" => Self::US(UsCertification::parse(cert)),
            "AR" => Self::AR(ArCertification::parse(cert)),
            "AT" => Self::AT(AtCertification::parse(cert)),
            "BE" => Self::BE(BeCertification::parse(cert)),
            "BG" => Self::BG(BgCertification::parse(cert)),
            "HK" => Self::HK(HkCertification::parse(cert)),
            "ID" => Self::ID(IdCertification::parse(cert)),
            "IL" => Self::IL(IlCertification::parse(cert)),
            "IN" => Self::IN(InCertification::parse(cert)),
            "IT" => Self::IT(ItCertification::parse(cert)),
            "JP" => Self::JP(JpCertification::parse(cert)),
            "KR" => Self::KR(KrCertification::parse(cert)),
            "MX" => Self::MX(MxCertification::parse(cert)),
            "MY" => Self::MY(MyCertification::parse(cert)),
            "NZ" => Self::NZ(NzCertification::parse(cert)),
            "PH" => Self::PH(PhCertification::parse(cert)),
            "RO" => Self::RO(RoCertification::parse(cert)),
            "RU" => Self::RU(RuCertification::parse(cert)),
            "SG" => Self::SG(SgCertification::parse(cert)),
            "SK" => Self::SK(SkCertification::parse(cert)),
            "TH" => Self::TH(ThCertification::parse(cert)),
            "TR" => Self::TR(TrCertification::parse(cert)),
            "TW" => Self::TW(TwCertification::parse(cert)),
            "UA" => Self::UA(UaCertification::parse(cert)),
            "ZA" => Self::ZA(ZaCertification::parse(cert)),
            _ => Self::Other {
                country,
                certification: cert.to_owned(),
            },
        }
    }

    /// Formats the certification as `"COUNTRY:CERT"`, or returns `None` if either part is empty.
    pub fn to_code(&self) -> Option<String> {
        let country = self.country();
        let cert = self.as_str();
        if country.is_empty() || cert.is_empty() {
            return None;
        }
        Some(format!("{country}:{cert}"))
    }

    /// Returns the ISO 3166-1 alpha-2 country code.
    pub fn country(&self) -> &str {
        match self {
            Self::AU(_) => "AU",
            Self::BR(_) => "BR",
            Self::CA(_) => "CA",
            Self::CH(_) => "CH",
            Self::CZ(_) => "CZ",
            Self::DE(_) => "DE",
            Self::DK(_) => "DK",
            Self::ES(_) => "ES",
            Self::FI(_) => "FI",
            Self::FR(_) => "FR",
            Self::GB(_) => "GB",
            Self::GR(_) => "GR",
            Self::HU(_) => "HU",
            Self::IE(_) => "IE",
            Self::NL(_) => "NL",
            Self::NO(_) => "NO",
            Self::PL(_) => "PL",
            Self::PT(_) => "PT",
            Self::SE(_) => "SE",
            Self::US(_) => "US",
            Self::AR(_) => "AR",
            Self::AT(_) => "AT",
            Self::BE(_) => "BE",
            Self::BG(_) => "BG",
            Self::HK(_) => "HK",
            Self::ID(_) => "ID",
            Self::IL(_) => "IL",
            Self::IN(_) => "IN",
            Self::IT(_) => "IT",
            Self::JP(_) => "JP",
            Self::KR(_) => "KR",
            Self::MX(_) => "MX",
            Self::MY(_) => "MY",
            Self::NZ(_) => "NZ",
            Self::PH(_) => "PH",
            Self::RO(_) => "RO",
            Self::RU(_) => "RU",
            Self::SG(_) => "SG",
            Self::SK(_) => "SK",
            Self::TH(_) => "TH",
            Self::TR(_) => "TR",
            Self::TW(_) => "TW",
            Self::UA(_) => "UA",
            Self::ZA(_) => "ZA",
            Self::Other { country, .. } => country.as_str(),
        }
    }

    /// Returns the name of the country's rating authority/system, if known.
    pub fn rating_system(&self) -> Option<&'static str> {
        match self {
            Self::AU(_) => Some("ACB"),
            Self::BR(_) => Some("ClassInd"),
            Self::CA(_) => Some("CHVRS"),
            Self::CH(_) => Some("CNFC"),
            Self::CZ(_) => None,
            Self::DE(_) => Some("FSK"),
            Self::DK(_) => Some("Medierådet"),
            Self::ES(_) => Some("ICAA"),
            Self::FI(_) => Some("KAVI"),
            Self::FR(_) => Some("CNC"),
            Self::GB(_) => Some("BBFC"),
            Self::GR(_) => None,
            Self::HU(_) => Some("NMHH"),
            Self::IE(_) => Some("IFCO"),
            Self::NL(_) => Some("Kijkwijzer"),
            Self::NO(_) => Some("Medietilsynet"),
            Self::PL(_) => None,
            Self::PT(_) => Some("IGAC"),
            Self::SE(_) => Some("Statens medieråd"),
            Self::US(_) => Some("MPA"),
            Self::AR(_) => Some("INCAA"),
            Self::AT(_) => Some("JMK"),
            Self::BE(_) => Some("Cinecheck"),
            Self::BG(_) => None,
            Self::HK(_) => None,
            Self::ID(_) => Some("LSF"),
            Self::IL(_) => None,
            Self::IN(_) => Some("CBFC"),
            Self::IT(_) => Some("MiC"),
            Self::JP(_) => Some("Eirin"),
            Self::KR(_) => Some("KMRB"),
            Self::MX(_) => Some("RTC"),
            Self::MY(_) => Some("LPF"),
            Self::NZ(_) => Some("OFLC"),
            Self::PH(_) => Some("MTRCB"),
            Self::RO(_) => Some("CNC"),
            Self::RU(_) => None,
            Self::SG(_) => Some("IMDA"),
            Self::SK(_) => None,
            Self::TH(_) => None,
            Self::TR(_) => None,
            Self::TW(_) => None,
            Self::UA(_) => None,
            Self::ZA(_) => Some("FPB"),
            Self::Other { .. } => None,
        }
    }

    /// Returns the canonical certification string.
    pub fn as_str(&self) -> &str {
        match self {
            Self::AU(c) => c.as_str(),
            Self::BR(c) => c.as_str(),
            Self::CA(c) => c.as_str(),
            Self::CH(c) => c.as_str(),
            Self::CZ(c) => c.as_str(),
            Self::DE(c) => c.as_str(),
            Self::DK(c) => c.as_str(),
            Self::ES(c) => c.as_str(),
            Self::FI(c) => c.as_str(),
            Self::FR(c) => c.as_str(),
            Self::GB(c) => c.as_str(),
            Self::GR(c) => c.as_str(),
            Self::HU(c) => c.as_str(),
            Self::IE(c) => c.as_str(),
            Self::NL(c) => c.as_str(),
            Self::NO(c) => c.as_str(),
            Self::PL(c) => c.as_str(),
            Self::PT(c) => c.as_str(),
            Self::SE(c) => c.as_str(),
            Self::US(c) => c.as_str(),
            Self::AR(c) => c.as_str(),
            Self::AT(c) => c.as_str(),
            Self::BE(c) => c.as_str(),
            Self::BG(c) => c.as_str(),
            Self::HK(c) => c.as_str(),
            Self::ID(c) => c.as_str(),
            Self::IL(c) => c.as_str(),
            Self::IN(c) => c.as_str(),
            Self::IT(c) => c.as_str(),
            Self::JP(c) => c.as_str(),
            Self::KR(c) => c.as_str(),
            Self::MX(c) => c.as_str(),
            Self::MY(c) => c.as_str(),
            Self::NZ(c) => c.as_str(),
            Self::PH(c) => c.as_str(),
            Self::RO(c) => c.as_str(),
            Self::RU(c) => c.as_str(),
            Self::SG(c) => c.as_str(),
            Self::SK(c) => c.as_str(),
            Self::TH(c) => c.as_str(),
            Self::TR(c) => c.as_str(),
            Self::TW(c) => c.as_str(),
            Self::UA(c) => c.as_str(),
            Self::ZA(c) => c.as_str(),
            Self::Other { certification, .. } => certification.as_str(),
        }
    }
}

impl fmt::Display for MovieCertification {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_all_20_radarr_certifications() {
        let json = r#"[
            {"Country": "AU", "Certification": "G"},
            {"Country": "BR", "Certification": "L"},
            {"Country": "CA", "Certification": "PG"},
            {"Country": "CH", "Certification": "12"},
            {"Country": "CZ", "Certification": "U"},
            {"Country": "DE", "Certification": "12"},
            {"Country": "DK", "Certification": "15"},
            {"Country": "ES", "Certification": "A"},
            {"Country": "FI", "Certification": "K-12"},
            {"Country": "FR", "Certification": "TP"},
            {"Country": "GB", "Certification": "U"},
            {"Country": "GR", "Certification": "Κ"},
            {"Country": "HU", "Certification": "KN"},
            {"Country": "IE", "Certification": "PG"},
            {"Country": "NL", "Certification": "12"},
            {"Country": "NO", "Certification": "15"},
            {"Country": "PL", "Certification": "AL"},
            {"Country": "PT", "Certification": "M/12"},
            {"Country": "SE", "Certification": "15"},
            {"Country": "US", "Certification": "NR"}
        ]"#;

        let certs: Vec<MovieCertification> = serde_json::from_str(json).unwrap();
        assert_eq!(
            certs,
            vec![
                MovieCertification::AU(AuCertification::G),
                MovieCertification::BR(BrCertification::L),
                MovieCertification::CA(CaCertification::Pg),
                MovieCertification::CH(ChCertification::Age12),
                MovieCertification::CZ(CzCertification::U),
                MovieCertification::DE(DeCertification::Age12),
                MovieCertification::DK(DkCertification::Age15),
                MovieCertification::ES(EsCertification::Apta),
                MovieCertification::FI(FiCertification::K12),
                MovieCertification::FR(FrCertification::Tp),
                MovieCertification::GB(GbCertification::U),
                MovieCertification::GR(GrCertification::K),
                MovieCertification::HU(HuCertification::Kn),
                MovieCertification::IE(IeCertification::Pg),
                MovieCertification::NL(NlCertification::Age12),
                MovieCertification::NO(NoCertification::Age15),
                MovieCertification::PL(PlCertification::Al),
                MovieCertification::PT(PtCertification::M12),
                MovieCertification::SE(SeCertification::Age15),
                MovieCertification::US(UsCertification::Nr),
            ]
        );
        assert_eq!(certs[19].rating_system(), Some("MPA"));
        assert_eq!(certs[10].rating_system(), Some("BBFC"));
        assert_eq!(certs[5].rating_system(), Some("FSK"));
        assert_eq!(certs[11].country(), "GR");
        assert_eq!(certs[11].as_str(), "K");
    }

    #[test]
    fn deserializes_extra_countries_and_fallbacks() {
        let json = r#"[
            {"Country": "JP", "Certification": "PG12"},
            {"Country": "IN", "Certification": "U/A"},
            {"Country": "NZ", "Certification": "M"},
            {"Country": "ZZ", "Certification": "16+"},
            {"Country": "US", "Certification": "Approved"}
        ]"#;

        let certs: Vec<MovieCertification> = serde_json::from_str(json).unwrap();
        assert_eq!(
            certs,
            vec![
                MovieCertification::JP(JpCertification::Pg12),
                MovieCertification::IN(InCertification::Ua),
                MovieCertification::NZ(NzCertification::M),
                MovieCertification::Other {
                    country: "ZZ".into(),
                    certification: "16+".into(),
                },
                MovieCertification::US(UsCertification::Other("Approved".into())),
            ]
        );
        assert_eq!(certs[0].rating_system(), Some("Eirin"));
        assert_eq!(certs[1].rating_system(), Some("CBFC"));
        assert_eq!(certs[2].rating_system(), Some("OFLC"));
        assert_eq!(certs[3].rating_system(), None);
        assert_eq!(certs[4].as_str(), "Approved");
    }

    #[test]
    fn parses_and_formats_certification_codes() {
        assert_eq!(
            MovieCertification::parse("fi", " 12 ").to_code().as_deref(),
            Some("FI:K-12")
        );
        assert_eq!(
            MovieCertification::parse("us", "pg-13").to_code().as_deref(),
            Some("US:PG-13")
        );
        assert_eq!(MovieCertification::parse("US", "").to_code(), None);
        assert_eq!(MovieCertification::parse("  ", "PG").to_code(), None);
    }
}
