//! SurrealDB version parsing and startup compatibility policy.
use crate::error::MemoryError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerVersion {
    pub(crate) major: u64,
    pub(crate) prerelease: bool,
    pub(crate) display: String,
}

impl ServerVersion {
    pub(crate) fn new(major: u64, prerelease: bool, display: impl Into<String>) -> Self {
        Self {
            major,
            prerelease,
            display: display.into(),
        }
    }
}

pub(crate) fn parse_server_version(value: &str) -> Result<ServerVersion, MemoryError> {
    let invalid = || {
        MemoryError::ConfigInvalid(format!(
            "SurrealDB server returned an invalid semantic version `{value}`"
        ))
    };

    if value.is_empty() || value.trim() != value {
        return Err(invalid());
    }

    let without_build = value.split_once('+').map_or(value, |(version, build)| {
        if build.is_empty() || !valid_dot_identifiers(build, false) {
            return "";
        }
        version
    });
    if without_build.is_empty() {
        return Err(invalid());
    }

    let (core, prerelease) = match without_build.split_once('-') {
        Some((core, prerelease)) => {
            if prerelease.is_empty() || !valid_dot_identifiers(prerelease, true) {
                return Err(invalid());
            }
            (core, true)
        }
        None => (without_build, false),
    };

    let mut components = core.split('.');
    let major = parse_numeric_component(components.next().ok_or_else(invalid)?)?;
    parse_numeric_component(components.next().ok_or_else(invalid)?)?;
    parse_numeric_component(components.next().ok_or_else(invalid)?)?;
    if components.next().is_some() {
        return Err(invalid());
    }

    Ok(ServerVersion::new(major, prerelease, value))
}

fn parse_numeric_component(component: &str) -> Result<u64, MemoryError> {
    if component.is_empty()
        || (component.len() > 1 && component.starts_with('0'))
        || !component.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(MemoryError::ConfigInvalid(format!(
            "SurrealDB server returned an invalid semantic version component `{component}`"
        )));
    }
    component.parse().map_err(|_| {
        MemoryError::ConfigInvalid(format!(
            "SurrealDB server returned an invalid semantic version component `{component}`"
        ))
    })
}

fn valid_dot_identifiers(value: &str, reject_numeric_leading_zero: bool) -> bool {
    value.split('.').all(|identifier| {
        !identifier.is_empty()
            && identifier
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            && !(reject_numeric_leading_zero
                && identifier.len() > 1
                && identifier.starts_with('0')
                && identifier.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ServerCompatibility {
    LegacyCompatible,
    V4Maintenance,
}

pub(crate) fn classify_server_version(
    version: &ServerVersion,
) -> Result<ServerCompatibility, MemoryError> {
    if version.prerelease {
        return Err(MemoryError::ConfigInvalid(format!(
            "SurrealDB prerelease `{}` is not supported for automatic startup",
            version.display
        )));
    }

    match version.major {
        3 => Ok(ServerCompatibility::LegacyCompatible),
        4 => Ok(ServerCompatibility::V4Maintenance),
        major => Err(MemoryError::ConfigInvalid(format!(
            "SurrealDB major version {major} is unsupported; expected stable 3.x or 4.x"
        ))),
    }
}
