"""Config flow: a single entry without options."""

from __future__ import annotations

from typing import Any

from homeassistant.config_entries import ConfigFlow, ConfigFlowResult

from .const import DOMAIN


class ElectricalMapConfigFlow(ConfigFlow, domain=DOMAIN):
    """Add the Electrical map once."""

    VERSION = 1

    async def async_step_user(
        self, user_input: dict[str, Any] | None = None
    ) -> ConfigFlowResult:
        if user_input is not None:
            return self.async_create_entry(title="Electrical map", data={})
        return self.async_show_form(step_id="user")
