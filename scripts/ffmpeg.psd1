# The FFmpeg shipped with Gracil's installer: the exact build Gracil is tested with.
# scripts/stage-installer.ps1 only accepts executables with these hashes. See docs/development/ffmpeg.md.
@{
    Build         = 'n9.1-70-g8012bd6348-20261231 win64-gpl-9.1'
    Builder       = 'https://github.com/BtbN/FFmpeg-Builds'
    Download      = 'https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-12-31-12-43/ffmpeg-n9.1-70-g8012bd6348-win64-gpl-9.1.zip'
    Source        = 'https://git.ffmpeg.org/gitweb/ffmpeg.git/commit/8012bd6348'
    License       = 'GPL version 3 or later'
    FFmpegSha256  = 'b2d5302071a3b4b51e5df4e83e928c0fd13facdb9818b5d6f1e44238720f3493'
    FFprobeSha256 = '3a2fe1be8f7a8663a2fcbaf222b972f239b10277d5b6b470e421a002dd458c80'
}
