"""Electrical map: serves the editor/viewer app and stores the project file.

The project is a plain JSON file at `<config>/electrical_map/house.json` (the previous version
is kept as `house.json.bak`). Any signed-in user can read and save it through
`/api/electrical_map/project`.
"""

from __future__ import annotations

import asyncio
import hashlib
import json
import logging
import os
from http import HTTPStatus
from pathlib import Path

from aiohttp import web

from homeassistant.components import frontend
from homeassistant.components.http import HomeAssistantView, StaticPathConfig
from homeassistant.config_entries import ConfigEntry
from homeassistant.core import HomeAssistant

from .const import API_URL, DOMAIN, EVENT_SAVED, MAX_BYTES, PANEL_PATH, STATIC_URL

_LOGGER = logging.getLogger(__name__)

WWW = Path(__file__).parent / "www"


async def async_setup_entry(hass: HomeAssistant, entry: ConfigEntry) -> bool:
    """Serve the app, register the API and add the sidebar panel."""
    data = hass.data.setdefault(DOMAIN, {})
    # Static paths and views can't be unregistered, so only register them once per run.
    if not data.get("http_registered"):
        if not (WWW / "index.html").is_file():
            _LOGGER.error(
                "The app files are missing from %s; install a release build", WWW
            )
        await hass.http.async_register_static_paths(
            [StaticPathConfig(STATIC_URL, str(WWW), cache_headers=False)]
        )
        hass.http.register_view(
            ProjectView(hass, Path(hass.config.path(DOMAIN, "house.json")))
        )
        data["http_registered"] = True

    frontend.async_register_built_in_panel(
        hass,
        component_name="iframe",
        sidebar_title="Electrical",
        sidebar_icon="mdi:flash",
        frontend_url_path=PANEL_PATH,
        config={"url": f"{STATIC_URL}/index.html"},
        require_admin=False,
    )
    return True


async def async_unload_entry(hass: HomeAssistant, entry: ConfigEntry) -> bool:
    """Remove the sidebar panel."""
    frontend.async_remove_panel(hass, PANEL_PATH)
    return True


def _etag(data: bytes) -> str:
    return '"' + hashlib.sha256(data).hexdigest()[:16] + '"'


def _read(path: Path) -> bytes | None:
    try:
        return path.read_bytes()
    except FileNotFoundError:
        return None


def _write(path: Path, data: bytes, previous: bytes | None) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    if previous is not None and previous != data:
        path.with_name(path.name + ".bak").write_bytes(previous)
    tmp = path.with_name(path.name + ".tmp")
    tmp.write_bytes(data)
    os.replace(tmp, path)


class ProjectView(HomeAssistantView):
    """GET / PUT the project file. ETags guard against overwriting other saves."""

    url = API_URL
    name = "api:electrical_map:project"
    requires_auth = True

    def __init__(self, hass: HomeAssistant, path: Path) -> None:
        self._hass = hass
        self._path = path
        self._lock = asyncio.Lock()

    async def get(self, request: web.Request) -> web.Response:
        data = await self._hass.async_add_executor_job(_read, self._path)
        if data is None:
            return web.Response(status=HTTPStatus.NOT_FOUND, text="No project saved yet")
        tag = _etag(data)
        headers = {"ETag": tag, "Cache-Control": "no-store"}
        if request.headers.get("If-None-Match") == tag:
            return web.Response(status=HTTPStatus.NOT_MODIFIED, headers=headers)
        return web.Response(body=data, content_type="application/json", headers=headers)

    async def put(self, request: web.Request) -> web.Response:
        if (request.content_length or 0) > MAX_BYTES:
            return web.Response(status=HTTPStatus.REQUEST_ENTITY_TOO_LARGE)
        data = await request.read()
        if len(data) > MAX_BYTES:
            return web.Response(status=HTTPStatus.REQUEST_ENTITY_TOO_LARGE)
        try:
            doc = json.loads(data)
        except ValueError as err:
            return web.Response(status=HTTPStatus.BAD_REQUEST, text=f"Invalid JSON: {err}")
        if not isinstance(doc, dict) or "version" not in doc:
            return web.Response(
                status=HTTPStatus.BAD_REQUEST, text="Not an electrical map project"
            )

        async with self._lock:
            current = await self._hass.async_add_executor_job(_read, self._path)
            expected = request.headers.get("If-Match")
            if expected and current is not None and expected != _etag(current):
                return web.Response(
                    status=HTTPStatus.CONFLICT, text="The project was changed elsewhere"
                )
            await self._hass.async_add_executor_job(_write, self._path, data, current)

        tag = _etag(data)
        self._hass.bus.async_fire(EVENT_SAVED, {"etag": tag})
        return self.json({"etag": tag}, headers={"ETag": tag})
