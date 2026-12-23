# Path of your Home Assistant config directory (the one containing configuration.yaml).
ha_config := env_var_or_default("HA_CONFIG", "")
# Where the app is served from inside Home Assistant (www/electrical -> /local/electrical).
base_path := env_var_or_default("BASE_PATH", "local/electrical")

# Dev server with hot reload.
serve:
    dx serve --web

test:
    cargo test

# Regenerate schema/project.schema.json from src/model.rs.
schema:
    UPDATE_SCHEMA=1 cargo test schema

# Release build for Home Assistant into dist/.
bundle:
    rm -rf dist target/dx/electrical-map/release/web/public
    dx bundle --web --release --base-path {{base_path}} --out-dir dist
    @echo "Bundle ready in dist/public"

# Copy the bundle into Home Assistant: HA_CONFIG=/path/to/ha/config just deploy
deploy: bundle
    @test -n "{{ha_config}}" || (echo "Set HA_CONFIG to your Home Assistant config directory" && exit 1)
    mkdir -p "{{ha_config}}/www/electrical"
    rsync -a --exclude 'house.json' dist/public/ "{{ha_config}}/www/electrical/"
    @echo "Deployed. Put your project at {{ha_config}}/www/electrical/house.json"
