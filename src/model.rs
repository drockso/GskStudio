use crate::i18n::tr;
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Model {
    // Keep older workspaces readable without guessing a network controller.
    #[serde(alias = "980MDa", alias = "980MD")]
    Unselected,
    #[default]
    #[serde(rename = "980MDc")]
    Mdc,
    #[serde(rename = "980MDi")]
    Mdi,
    #[serde(rename = "980TDc")]
    Tdc,
    #[serde(rename = "980TTc")]
    Ttc,
    #[serde(rename = "988T")]
    T,
    #[serde(rename = "988TA")]
    Ta,
    #[serde(rename = "988TC")]
    Tc,
}

impl Model {
    pub const ALL: [Self; 7] = [
        Self::Mdc,
        Self::Mdi,
        Self::Tdc,
        Self::Ttc,
        Self::T,
        Self::Ta,
        Self::Tc,
    ];

    pub fn from_code(code: &str) -> Self {
        match code {
            "3" | "2" => Self::Unselected,
            "11" => Self::Tdc,
            "12" => Self::Ttc,
            "1" => Self::T,
            "20" => Self::Ta,
            "22" => Self::Tc,
            _ => Self::Mdc,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Unselected => tr("Выберите модель"),
            Self::Mdc => "980MDc",
            Self::Mdi => "980MDi",
            Self::Tdc => "980TDc",
            Self::Ttc => "980TTc",
            Self::T => "988T",
            Self::Ta => "988TA",
            Self::Tc => "988TC",
        }
    }

    pub fn profile(self) -> Self {
        if self == Self::Mdi { Self::Mdc } else { self }
    }

    pub fn check_network(self) -> Result<(), String> {
        if self == Self::Unselected {
            Err(tr("Выберите сетевую модель ЧПУ в настройках.").into())
        } else {
            Ok(())
        }
    }

    pub fn files(self) -> &'static [&'static str] {
        match self.profile() {
            Self::Ttc => &["PARAMDB.PAR", "TOFF.CMP", "WOFF.WMP", "TOFF2.CMP"],
            Self::Unselected => &[],
            _ => &["PARAM.PAR", "TOFF.CMP", "WOFF.WMP", "MACRO.MCO"],
        }
    }
}

impl fmt::Display for Model {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if *self == Self::Unselected {
            return f.write_str(self.name());
        }
        write!(f, "GSK {}", self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;
    #[test]
    fn settings_roundtrip() {
        let mut lib = Library::default();
        for m in Model::ALL {
            lib.model = m;
            let stored = serde_json::to_value(&lib).unwrap();
            assert_eq!(stored["model"], m.name());
            assert_eq!(serde_json::from_value::<Library>(stored).unwrap().model, m);
        }
        let mut old = serde_json::to_value(&lib).unwrap();
        old.as_object_mut().unwrap().remove("model");
        assert_eq!(
            serde_json::from_value::<Library>(old).unwrap().model,
            Model::Mdc
        );
        assert_eq!(Model::Mdi.profile(), Model::Mdc);
        assert_eq!(Model::Mdi.files(), Model::Mdc.files());
        for (code, name) in [("2", "980MD"), ("3", "980MDa")] {
            let mut stored = serde_json::to_value(&lib).unwrap();
            stored["model"] = name.into();
            let restored = serde_json::from_value::<Library>(stored).unwrap();
            assert_eq!(restored.model, Model::from_code(code));
            assert!(restored.model.check_network().is_err());
            assert!(!Model::ALL.contains(&restored.model));
        }
        assert!(Model::ALL.iter().all(|m| m.check_network().is_ok()));
        assert!(Model::Mdi.check_network().is_ok());
    }
}
