#!/usr/bin/env bash
# Rilis satu versi baru OpenBoard.
#
# Yang dikerjakan:
#   1. menghitung versi berikutnya dari Conventional Commits sejak commit rilis
#      terakhir (`chore(release): vX.Y.Z`), atau sejak tag terakhir kalau repo
#      belum punya commit rilis. Lihat bagian "Versi terakhir" untuk alasannya.
#   2. menulis entri baru di CHANGELOG.md
#   3. menstempel versi ke core/Cargo.toml, desktop/Cargo.toml, dan Cargo.lock
#      keduanya (app Mac dapat versinya dari tag lewat release.yml: VERSION=x.y.z)
#   4. commit `chore(release): vX.Y.Z` + annotated tag
#
# Yang TIDAK dikerjakan: `git push`. Perintah push hanya dicetak di akhir.
# Alasannya sengaja: tag yang sudah terlanjur dipush tidak boleh dipindahkan lagi,
# jadi keputusan mendorong ke remote selalu di tangan manusia.
# Tag `v*` yang dipush menjalankan .github/workflows/release.yml (build Mac,
# Linux, Windows lalu GitHub Release).
#
# Pemakaian:
#   scripts/release.sh [major|minor|patch|rc|release|X.Y.Z] [opsi]
#
# Opsi:
#   --dry-run                  tampilkan rencana, jangan ubah apa pun
#   --yes                      jangan tanya konfirmasi
#   --peer "nama>=versi"       baris Requires: di pesan tag (boleh diulang)
#   --allow-dirty              izinkan working tree kotor (untuk uji coba saja)
#
# Contoh:
#   scripts/release.sh --dry-run
#   scripts/release.sh minor
#   scripts/release.sh rc
#
# Menentukan bump secara manual:
#   Tanpa argumen, bump dihitung sendiri dari Conventional Commits. Kalau sejak
#   tag terakhir hanya ada commit chore/docs/ci, skrip berhenti dengan FATAL
#   karena tidak ada yang perlu dirilis. Sebutkan bump-nya untuk menimpa itu:
#
#     scripts/release.sh patch      v1.0.0 -> v1.0.1   perbaikan, tanpa API baru
#     scripts/release.sh minor      v1.0.0 -> v1.1.0   ada fitur, tetap kompatibel
#     scripts/release.sh major      v1.0.0 -> v2.0.0   ada yang breaking
#     scripts/release.sh 1.4.2      versi eksplisit; awalan 'v' boleh ada/tidak
#     scripts/release.sh 1.1.0-rc.1 mulai jalur pra-rilis baru
#
#   Versi eksplisit dipakai apa adanya -- tidak dicek harus lebih besar dari tag
#   terakhir. Pastikan sendiri urutannya benar. Kalau tag-nya sudah ada, skrip
#   menolak. Bump major/minor/patch/rc/release (otomatis maupun disebut) DICEK:
#   hasilnya harus lebih besar dari tag tertinggi di repo.
#
#   Biasakan menengok dulu sebelum benar-benar menandai:
#     scripts/release.sh patch --dry-run

set -euo pipefail

# Selalu bekerja dari akar repo, berapa pun dalamnya pemanggil berada.
REPO_ROOT="$(git rev-parse --show-toplevel)"
cd "$REPO_ROOT"
REPO_NAME="$(basename "$REPO_ROOT")"

# Branch yang boleh dirilis. Tag di branch fitur menggantung di luar garis utama
# sejarah dan tidak akan pernah terlihat oleh `git describe` di main.
RELEASE_BRANCHES="main"

BUMP=""
DRY_RUN=0
ASSUME_YES=0
ALLOW_DIRTY=0
PEERS=()

die()  { printf 'FATAL: %s\n' "$*" >&2; exit 1; }
log()  { printf '  %s\n' "$*"; }
warn() { printf 'PERINGATAN: %s\n' "$*" >&2; }

# Sukses kalau $1 berbentuk X.Y.Z atau X.Y.Z-pre (tanpa awalan 'v').
is_semver() {
  [[ "$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]]
}

# Sukses kalau versi $1 > versi $2 (keduanya tanpa 'v', sudah lolos is_semver).
# Aturan semver yang relevan untuk repo ini: X.Y.Z dibanding per angka, lalu
# versi tanpa pra-rilis lebih besar dari pra-rilisnya (1.0.0 > 1.0.0-rc.3), dan
# antar pra-rilis `rc.N` dibanding per angka N. `sort -V` dan `--sort=v:refname`
# tidak dipakai karena keduanya menganggap 1.0.0-rc.1 lebih besar dari 1.0.0.
semver_gt() {
  local a="$1" b="$2" ab bb ap="" bp="" i x y
  ab="${a%%-*}"; bb="${b%%-*}"
  case "$a" in *-*) ap="${a#*-}" ;; esac
  case "$b" in *-*) bp="${b#*-}" ;; esac
  for i in 1 2 3; do
    x="$(printf '%s' "$ab" | cut -d. -f"$i")"
    y="$(printf '%s' "$bb" | cut -d. -f"$i")"
    [ "$((10#$x))" -gt "$((10#$y))" ] && return 0
    [ "$((10#$x))" -lt "$((10#$y))" ] && return 1
  done
  [ "$ap" = "$bp" ] && return 1
  [ -z "$ap" ] && return 0
  [ -z "$bp" ] && return 1
  x="${ap##*.}"; y="${bp##*.}"
  if [ "${ap%.*}" = "${bp%.*}" ]; then
    case "$x$y" in
      *[!0-9]*) ;;
      *) [ "$((10#$x))" -gt "$((10#$y))" ]; return ;;
    esac
  fi
  [[ "$ap" > "$bp" ]]
}

while [ $# -gt 0 ]; do
  case "$1" in
    major|minor|patch|rc|release) BUMP="$1"; shift ;;
    [0-9]*)                       BUMP="$1"; shift ;;
    --dry-run)                    DRY_RUN=1; shift ;;
    --yes|-y)                     ASSUME_YES=1; shift ;;
    --allow-dirty)                ALLOW_DIRTY=1; shift ;;
    --peer)                       [ $# -ge 2 ] || die "--peer butuh argumen"; PEERS+=("$2"); shift 2 ;;
    -h|--help)                    sed -n '2,/^[[:space:]]*$/p' "$0"; exit 0 ;;
    *)                            die "argumen tidak dikenal: $1" ;;
  esac
done

# --- Preflight ---------------------------------------------------------------

BRANCH="$(git rev-parse --abbrev-ref HEAD)"
if [ "$DRY_RUN" -eq 0 ]; then
  case " $RELEASE_BRANCHES " in
    *" $BRANCH "*) ;;
    *) die "branch '$BRANCH' bukan branch rilis ($RELEASE_BRANCHES).
       Merge dulu ke main. Untuk sekadar melihat usulan versi: --dry-run" ;;
  esac

  if [ "$ALLOW_DIRTY" -eq 0 ] && [ -n "$(git status --porcelain)" ]; then
    die "working tree kotor. Commit atau stash dulu supaya isi tag jelas."
  fi
fi

# --- Versi terakhir ----------------------------------------------------------
# Kenapa tidak cukup `git describe`: tag adalah pointer ke HASH commit. Begitu
# main di-rebase, commit rilis lama mendapat hash baru, sedangkan tag
# tetap menunjuk hash lama yang sudah tidak ada di garis branch. `git describe`
# lalu mundur ke tag yang lebih tua, dan bump-nya menabrak tag yang sudah ada.
#
# Yang selamat dari rebase adalah ISI commit: subject `chore(release): vX.Y.Z`
# yang ditulis skrip ini sendiri. Jadi basis dicari begini:
#   1. commit rilis terdekat di garis HEAD (`--topo-order` menjamin hasil
#      pertama memang yang paling dekat, tidak bergantung pada committer date);
#   2. kalau tag hasil `git describe` sama atau lebih baru dari commit itu
#      (mis. tag lama yang dibuat tanpa commit rilis), tag yang dipakai;
#   3. tidak ada keduanya: v0.0.0, dihitung dari seluruh sejarah.

RELEASE_RE='^chore\(release\): v[0-9]+\.[0-9]+\.[0-9]+'
REL_HASH=""
REL_VER=""
# --grep juga mencocokkan baris body, jadi subject divalidasi ulang di sini.
while IFS=$'\x1f' read -r h s; do
  [ -n "$h" ] || continue
  case "$s" in
    "chore(release): v"*) v="${s#chore(release): v}"
                          if is_semver "$v"; then REL_HASH="$h"; REL_VER="$v"; break; fi ;;
  esac
done <<< "$(git log --topo-order -E --grep="$RELEASE_RE" --format='%H%x1f%s' HEAD 2>/dev/null || true)"

DESC_TAG="$(git describe --tags --abbrev=0 2>/dev/null || true)"

ORPHAN_NOTE=""
if [ -n "$REL_HASH" ] && { [ -z "$DESC_TAG" ] \
     || ! git merge-base --is-ancestor "$REL_HASH" "$DESC_TAG^{commit}"; }; then
  # Commit rilis lebih baru dari tag mana pun yang terlihat di garis HEAD.
  LAST_TAG="v$REL_VER"
  BASE_REF="$REL_HASH"
  if git rev-parse -q --verify "refs/tags/$LAST_TAG" >/dev/null \
     && ! git merge-base --is-ancestor "$LAST_TAG^{commit}" HEAD; then
    ORPHAN_NOTE="tag $LAST_TAG yatim (kemungkinan hasil rebase): menunjuk $(git rev-parse --short "$LAST_TAG^{commit}"), di luar garis $BRANCH. Basis dipakai: $(git rev-parse --short "$REL_HASH")"
    warn "$ORPHAN_NOTE"
  fi
elif [ -n "$DESC_TAG" ]; then
  LAST_TAG="$DESC_TAG"
  BASE_REF="$DESC_TAG"
else
  LAST_TAG="v0.0.0"
  BASE_REF=""
  log "belum ada tag maupun commit rilis; menghitung dari commit pertama"
fi

if [ -n "$BASE_REF" ]; then
  RANGE="$BASE_REF..HEAD"
  BASE_LABEL="$(git log -1 --format='%h (%s)' "$BASE_REF^{commit}")"
else
  RANGE=""            # hitung dari seluruh sejarah
  BASE_LABEL="(seluruh sejarah)"
fi

# Pecah vX.Y.Z atau vX.Y.Z-rc.N
VER="${LAST_TAG#v}"
BASE="${VER%%-*}"
PRE=""
case "$VER" in *-*) PRE="${VER#*-}" ;; esac

MAJOR="${BASE%%.*}"
REST="${BASE#*.}"
MINOR="${REST%%.*}"
PATCH="${REST#*.}"

case "$MAJOR$MINOR$PATCH" in
  *[!0-9]*) die "tag terakhir '$LAST_TAG' bukan format vX.Y.Z" ;;
esac

# --- Kumpulkan commit --------------------------------------------------------
# \x1f (unit separator) dipakai sebagai pemisah supaya subject yang mengandung
# tanda baca apa pun tetap aman diurai.

COMMITS="$(git log --no-merges --reverse --format='%h%x1f%s' ${RANGE:+$RANGE})"
[ -n "$COMMITS" ] || die "tidak ada commit baru sejak $LAST_TAG"

BREAKING_BODY=0
if git log --no-merges --format='%B' ${RANGE:+$RANGE} | grep -q '^BREAKING CHANGE'; then
  BREAKING_BODY=1
fi

ADDED=""; FIXED=""; CHANGED=""; OTHER=""; BROKE=""
HAS_FEAT=0; HAS_FIX=0; HAS_BREAK=$BREAKING_BODY

while IFS=$'\x1f' read -r hash subject; do
  [ -n "$hash" ] || continue
  line="- ${subject} (${hash})"
  # Tanda breaking = `!` di mana pun SEBELUM titik dua. Sengaja tidak memakai
  # regex Conventional Commits yang ketat: repo ini menulis `hotfix!(jenkins):`
  # dan `feat! & refactor:`, bukan hanya `feat(scope)!:` yang baku.
  case "$subject" in
    *:*) case "${subject%%:*}" in
           *'!'*) BROKE="${BROKE}${line}"$'\n'; HAS_BREAK=1; continue ;;
         esac ;;
  esac
  case "$subject" in
    feat*)                       ADDED="${ADDED}${line}"$'\n';   HAS_FEAT=1 ;;
    fix*|hotfix*)                FIXED="${FIXED}${line}"$'\n';   HAS_FIX=1 ;;
    perf*|refactor*)             CHANGED="${CHANGED}${line}"$'\n'; HAS_FIX=1 ;;
    *)                           OTHER="${OTHER}${line}"$'\n' ;;
  esac
done <<< "$COMMITS"

# --- Tentukan versi berikutnya ----------------------------------------------

if [ -z "$BUMP" ]; then
  if   [ -n "$PRE" ];        then BUMP="rc"
  elif [ "$HAS_BREAK" -eq 1 ]; then BUMP="major"
  elif [ "$HAS_FEAT" -eq 1 ];  then BUMP="minor"
  elif [ "$HAS_FIX" -eq 1 ];   then BUMP="patch"
  else die "hanya ada commit chore/docs/ci sejak $LAST_TAG; tidak ada yang perlu dirilis.
       Kalau tetap ingin merilis, sebutkan bump-nya sendiri:
         scripts/release.sh patch      -> v${MAJOR}.${MINOR}.$((PATCH + 1))
         scripts/release.sh minor      -> v${MAJOR}.$((MINOR + 1)).0
         scripts/release.sh major      -> v$((MAJOR + 1)).0.0
         scripts/release.sh X.Y.Z      -> versi eksplisit
       Tambahkan --dry-run untuk melihat rencananya dulu."
  fi
  AUTO="(otomatis)"
else
  AUTO="(diminta manual)"
fi

case "$BUMP" in
  major)   NEXT="$((MAJOR + 1)).0.0" ;;
  minor)   NEXT="${MAJOR}.$((MINOR + 1)).0" ;;
  patch)   NEXT="${MAJOR}.${MINOR}.$((PATCH + 1))" ;;
  release) [ -n "$PRE" ] || die "'release' hanya berlaku kalau tag terakhir adalah pra-rilis"
           NEXT="$BASE" ;;
  rc)      [ -n "$PRE" ] || die "'rc' butuh tag terakhir berupa pra-rilis (mis. v1.0.0-rc.1).
           Untuk memulai jalur pra-rilis baru, sebutkan versinya: scripts/release.sh 1.0.0-rc.1"
           n="${PRE##*.}"
           case "$n" in *[!0-9]*) die "pra-rilis '$PRE' tidak berformat rc.N" ;; esac
           NEXT="${BASE}-${PRE%.*}.$((n + 1))" ;;
  *)       NEXT="${BUMP#v}" ;;
esac

TAG="v${NEXT}"
is_semver "$NEXT" || die "versi '$NEXT' bukan format X.Y.Z atau X.Y.Z-rc.N"

if git rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then
  tag_commit="$(git rev-parse --short "$TAG^{commit}")"
  if git merge-base --is-ancestor "$TAG^{commit}" HEAD; then
    where="ada di garis $BRANCH"
  else
    where="TIDAK ada di garis $BRANCH (kemungkinan main pernah di-rebase)"
  fi
  die "tag $TAG sudah ada, menunjuk $tag_commit $(git log -1 --format='(%s)' "$TAG^{commit}"),
       commit itu $where.
       Basis hitungan: $BASE_LABEL. Periksa dengan:
         git log --oneline --decorate -5 $TAG
         git log --oneline --topo-order -E --grep='$RELEASE_RE' -5 HEAD"
fi

# Bump hasil hitungan (bukan versi eksplisit) harus lebih tinggi dari tag
# tertinggi di repo, termasuk tag yang yatim karena rebase. Kalau tidak, basisnya
# hampir pasti salah. Hotfix yang memang sengaja di bawah tag tertinggi:
# sebutkan versinya secara eksplisit.
case "$BUMP" in
  major|minor|patch|rc|release)
    HIGHEST=""
    while read -r t; do
      [ -n "$t" ] || continue
      is_semver "${t#v}" || continue
      if [ -z "$HIGHEST" ] || semver_gt "${t#v}" "${HIGHEST#v}"; then HIGHEST="$t"; fi
    done <<< "$(git tag -l 'v[0-9]*')"
    if [ -n "$HIGHEST" ] && ! semver_gt "$NEXT" "${HIGHEST#v}"; then
      die "usulan $TAG tidak lebih besar dari tag tertinggi $HIGHEST.
       Basis hitungan: $BASE_LABEL -- kemungkinan basisnya salah.
       Kalau memang sengaja (mis. hotfix di bawah versi terbaru), sebutkan
       versinya sendiri: scripts/release.sh $NEXT"
    fi ;;
esac

# --- Rakit entri CHANGELOG ---------------------------------------------------

TODAY="$(date +%Y-%m-%d)"

# `return 0` di akhir bukan hiasan: tanpa itu fungsi mengembalikan status GAGAL
# setiap kali bagiannya kosong, dan di bawah `set -e` nasibnya bergantung pada
# kehalusan perilaku bash yang berbeda-beda antar versi. Skrip ini jalan di Git
# Bash (Windows) dan di VPS, jadi jangan menggantungkan diri pada itu.
section() {
  [ -n "$2" ] && printf '### %s\n\n%s\n' "$1" "$2"
  return 0
}

ENTRY="$(
  printf '## [%s] - %s\n\n' "$NEXT" "$TODAY"
  section "BREAKING" "$BROKE"
  section "Added"    "$ADDED"
  section "Changed"  "$CHANGED"
  section "Fixed"    "$FIXED"
  section "Other"    "$OTHER"
  for p in ${PEERS+"${PEERS[@]}"}; do printf 'Requires: %s\n' "$p"; done
)"

# --- Tampilkan rencana -------------------------------------------------------

printf '\n%s\n' "== rencana rilis $REPO_NAME =="
log "branch      : $BRANCH"
log "tag terakhir: $LAST_TAG"
log "basis       : $BASE_LABEL"
[ -z "$ORPHAN_NOTE" ] || log "catatan     : $ORPHAN_NOTE"
log "bump        : $BUMP $AUTO"
log "tag baru    : $TAG"
log "commit      : $(printf '%s\n' "$COMMITS" | wc -l | tr -d ' ') buah"
printf '\n%s\n\n' "$ENTRY"

if [ "$DRY_RUN" -eq 1 ]; then
  printf '%s\n' "--dry-run: tidak ada berkas yang diubah."
  exit 0
fi

if [ "$ASSUME_YES" -eq 0 ]; then
  printf 'Lanjut merilis %s? [y/N] ' "$TAG"
  read -r answer < /dev/tty
  case "$answer" in [yY]*) ;; *) die "dibatalkan" ;; esac
fi

# --- Tulis CHANGELOG ---------------------------------------------------------

[ -f CHANGELOG.md ] || die "CHANGELOG.md tidak ada. Buat dulu, minimal berisi baris '## [Unreleased]'."
grep -q '^## \[Unreleased\]' CHANGELOG.md || die "CHANGELOG.md tidak punya bagian '## [Unreleased]'."

TMP="$(mktemp)"
awk -v entry="$ENTRY" '
  { print }
  /^## \[Unreleased\]/ && !done { print ""; print entry; done = 1 }
' CHANGELOG.md > "$TMP"
mv "$TMP" CHANGELOG.md
log "CHANGELOG.md diperbarui"

# --- Stempel versi ke berkas -------------------------------------------------
# `0,/re/` membatasi sed ke kemunculan PERTAMA saja: baris `version = "..."`
# pertama di Cargo.toml adalah milik [package], bukan versi dependency.
# Cargo.lock disunting langsung (baris version tepat setelah `name = "<crate>"`)
# supaya tidak butuh jaringan dan tidak ikut menaikkan dependency lain.

VERSION_FILES="core/Cargo.toml desktop/Cargo.toml core/Cargo.lock desktop/Cargo.lock"

for f in core/Cargo.toml desktop/Cargo.toml; do
  [ -f "$f" ] || die "$f tidak ada"
  grep -q '^version = "' "$f" || die "$f tidak punya baris 'version = \"...\"'"
  sed -i -E "0,/^version = \"[^\"]*\"/s//version = \"$NEXT\"/" "$f"
  log "$f -> $NEXT"
done

stamp_lock() {
  local lock="$1"; shift
  [ -f "$lock" ] || return 0
  local tmp
  tmp="$(mktemp)"
  awk -v ver="$NEXT" -v names="$*" '
    BEGIN { n = split(names, a, " "); for (i = 1; i <= n; i++) want["name = \"" a[i] "\""] = 1 }
    hit && /^version = "/ { print "version = \"" ver "\""; hit = 0; next }
    { hit = ($0 in want); print }
  ' "$lock" > "$tmp"
  mv "$tmp" "$lock"
  log "$lock -> $NEXT"
}
stamp_lock core/Cargo.lock openboard-core
stamp_lock desktop/Cargo.lock openboard-core openboard-desktop

# --- Commit + tag ------------------------------------------------------------

# Satu per satu, bukan satu `git add` berisi banyak pathspec: pathspec yang tidak
# cocok membuat `git add` gagal SELURUHNYA.
for f in CHANGELOG.md $VERSION_FILES; do
  if [ -f "$f" ]; then git add "$f"; fi
done
git commit -m "chore(release): $TAG" -m "Co-Authored-By: Claude <noreply@anthropic.com>"

# --cleanup=verbatim wajib: tanpa itu git membuang setiap baris yang diawali '#',
# dan entri CHANGELOG kita justru dibangun dari '## [versi]' dan '### Added'.
git tag -a "$TAG" --cleanup=verbatim -m "$REPO_NAME $TAG"$'\n\n'"$ENTRY"

printf '\n%s\n' "== $TAG dibuat =="
git --no-pager show "$TAG" --stat | head -40

printf '\n%s\n' "Belum dipush. Kalau isinya sudah benar:"
printf '  git push origin %s --follow-tags\n\n' "$BRANCH"
