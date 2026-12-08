#!/bin/sh
# Xcode's last build phase (the additions plan, checkpoint 5): the project's assets/ copied into
# the app's bundle as assets/, beside the app's binary, where saya-run's `files::read` finds a file
# by its name. What was copied before is replaced; a project with no assets/ copies nothing; a
# dotfile is left behind, as `saya build` leaves it.
set -eu

SOURCE="$SRCROOT/../assets"
DEST="$TARGET_BUILD_DIR/$UNLOCALIZED_RESOURCES_FOLDER_PATH/assets"
rm -rf "$DEST"
if [ -d "$SOURCE" ]; then
  mkdir -p "$DEST"
  rsync -a --exclude '.*' "$SOURCE/" "$DEST/"
fi
