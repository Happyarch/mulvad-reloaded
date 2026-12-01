import { Tray } from 'electron';

import { TrayIcon } from './tray-icon';

export type ShieldColor = 'green' | 'red' | 'yellow';

export function shieldIcon(standard: ShieldColor, selective: ShieldColor) {
  return new TrayIcon(`shield-${standard}-${selective}`).toNativeImage();
}

function getInitialIcon() {
  if (process.platform === 'linux') {
    return shieldIcon('yellow', 'yellow');
  }

  return new TrayIcon().toNativeImage();
}

export function createTray() {
  const initialIcon = getInitialIcon();

  const tray = new Tray(initialIcon);

  tray.setToolTip('Mullvad VPN');

  // disable double click on tray icon since it causes weird delay
  tray.setIgnoreDoubleClickEvents(true);

  return tray;
}
