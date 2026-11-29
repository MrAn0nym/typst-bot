use std::num::NonZeroU64;

use serenity::all::{GuildId, Http, UserId};

#[derive(Clone, Default)]
pub(crate) struct OwnerRestriction {
	owner_id: Option<UserId>,
}

impl OwnerRestriction {
	pub(crate) fn from_environment() -> Self {
		let value = match std::env::var("BOT_OWNER_ID") {
			Ok(value) => value,
			Err(std::env::VarError::NotPresent) => String::new(),
			Err(error) => panic!("BOT_OWNER_ID must be valid Unicode: {error}"),
		};
		let owner_id = parse_owner_id(Some(&value))
			.unwrap_or_else(|error| panic!("Invalid BOT_OWNER_ID: {error}"))
			.map(UserId::new);

		Self { owner_id }
	}

	pub(crate) async fn allows(&self, http: &Http, guild_id: Option<GuildId>) -> bool {
		let Some(owner_id) = self.owner_id else {
			return owner_allows_context(false, guild_id.map(GuildId::get), false);
		};
		let Some(guild_id) = guild_id else {
			return false;
		};

		match guild_id.member(http, owner_id).await {
			Ok(_) => owner_allows_context(true, Some(guild_id.get()), true),
			Err(error) => {
				eprintln!("WARN Unable to verify bot owner membership in guild {guild_id}: {error:?}");
				owner_allows_context(true, Some(guild_id.get()), false)
			}
		}
	}
}

fn parse_owner_id(value: Option<&str>) -> Result<Option<u64>, String> {
	let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
		return Ok(None);
	};
	let owner_id = value
		.parse::<u64>()
		.map_err(|error| format!("expected a numeric Discord user ID: {error}"))?;
	NonZeroU64::new(owner_id)
		.map(|owner_id| Some(owner_id.get()))
		.ok_or_else(|| "Discord user ID cannot be zero".to_owned())
}

fn owner_allows_context(
	owner_is_configured: bool,
	guild_id: Option<u64>,
	owner_is_member: bool,
) -> bool {
	!owner_is_configured || (guild_id.is_some() && owner_is_member)
}

#[cfg(test)]
mod tests {
	use super::{owner_allows_context, parse_owner_id};

	#[test]
	fn owner_id_can_be_omitted_or_parsed_as_a_discord_id() {
		assert_eq!(parse_owner_id(None).unwrap(), None);
		assert_eq!(parse_owner_id(Some("")).unwrap(), None);
		assert_eq!(
			parse_owner_id(Some(" 123456789 ")).unwrap(),
			Some(123_456_789)
		);
	}

	#[test]
	fn invalid_owner_ids_are_rejected() {
		assert!(parse_owner_id(Some("not-an-id")).is_err());
		assert!(parse_owner_id(Some("0")).is_err());
	}

	#[test]
	fn owner_restriction_requires_a_server_and_owner_membership() {
		assert!(owner_allows_context(false, None, false));
		assert!(!owner_allows_context(true, None, true));
		assert!(!owner_allows_context(true, Some(1), false));
		assert!(owner_allows_context(true, Some(1), true));
	}
}
