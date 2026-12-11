# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# The Wine versions windiff measures (sourced). Checked on 14 November 2026
# with `git ls-remote https://gitlab.winehq.org/wine/wine.git`:
#   master was 9f8c4ae4, which is the wine-11.22 tag (the fix queue in
#   ../wine-patches is written against it).
# The Wine Fedora 45 ships was wine-11.23 on 9 December 2026 (run
# 48320467667: wine-11.23-1.fc45, built with the Staging patches); the tag
# wine-11.23 is 6a4bd25b. ci/wine-master.sh only checks whether each patch
# also applies to that tag (Staging's patches are not applied there).
WINE_REPO=https://gitlab.winehq.org/wine/wine.git
WINE_MASTER=9f8c4ae4d35c7ff4153267aba9618c026f5f5583
WINE_FEDORA_NAME=wine-11.23
WINE_FEDORA_TAG=6a4bd25bb98dd0a840bef4a5ee8e8f4e07f3a987
