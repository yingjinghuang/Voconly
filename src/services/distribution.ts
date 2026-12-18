// Keep links inside the maintained fork. Never accept a URL from release metadata.
export const MAINTAINER = 'yingjinghuang';
export const PROFILE_URL = `https://github.com/${MAINTAINER}`;
export const REPOSITORY_URL = `${PROFILE_URL}/Voconly`;
export const RELEASES_URL = `${REPOSITORY_URL}/releases/latest`;

export function versionUrl(version: string) {
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error('Invalid release version');
  return `${REPOSITORY_URL}/releases/tag/codex-v${version}`;
}
