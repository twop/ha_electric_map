"""Constants for the Electrical map integration."""

DOMAIN = "electrical_map"

# The app is served from here (the bundle is built with `--base-path electrical_map`).
STATIC_URL = "/electrical_map"
# Sidebar panel: /electrical-map
PANEL_PATH = "electrical-map"
API_URL = "/api/electrical_map/project"
# Fired after every save, e.g. for automations.
EVENT_SAVED = "electrical_map_saved"

MAX_BYTES = 5 * 1024 * 1024
