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

# Build the app into the Home Assistant integration (served at /electrical_map).
ha-bundle:
    rm -rf target/dx/electrical-map/release/web/public custom_components/electrical_map/www
    dx bundle --web --release --base-path electrical_map --out-dir target/ha-dist
    mv target/ha-dist/public custom_components/electrical_map/www
    rm -rf target/ha-dist
    @echo "Integration ready in custom_components/electrical_map"

# Install the integration into Home Assistant: HA_CONFIG=/path/to/ha/config just deploy
deploy: ha-bundle
    @test -n "{{ha_config}}" || (echo "Set HA_CONFIG to your Home Assistant config directory" && exit 1)
    mkdir -p "{{ha_config}}/custom_components"
    rsync -a --delete --exclude '__pycache__' custom_components/electrical_map/ "{{ha_config}}/custom_components/electrical_map/"
    @echo "Installed. Restart Home Assistant, then add Electrical map under Settings > Devices & services."

# Tag the current commit as v<version from Cargo.toml> (push it yourself: git push origin v<version>).
tag:
    #!/usr/bin/env sh
    set -eu
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
    tag="v$version"
    if [ -n "$(git status --porcelain)" ]; then echo "Working tree has uncommitted changes; commit them first." >&2; exit 1; fi
    if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then echo "Tag $tag already exists; bump version in Cargo.toml." >&2; exit 1; fi
    git tag -a "$tag" -m "Release $tag"
    echo "Tagged $tag. Push it with: git push origin $tag"
