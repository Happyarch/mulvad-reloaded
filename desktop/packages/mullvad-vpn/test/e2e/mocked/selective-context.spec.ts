import { expect, test } from '@playwright/test';

import { RoutePath } from '../../../src/shared/routes';
import { startMockedApp } from './mocked-utils';

test.skip(process.platform !== 'linux');

test('Shows Selective status and edits its rotation interval', async () => {
  const { app, page, util } = await startMockedApp();
  try {
    await util.expectRoute(RoutePath.main);
    await util.ipc.daemon.selectiveStatus.handle('Selective VPN unavailable');
    await util.ipc.daemon.selectiveSettings.handle({
      preferredRelays: [],
      rotationIntervalSeconds: 86400,
    });

    const standardTab = page.getByRole('tab', { name: 'Standard' });
    const selectiveTab = page.getByRole('tab', { name: 'Selective' });
    await expect(standardTab).toHaveAttribute('aria-selected', 'true');
    await standardTab.press('ArrowRight');
    await expect(selectiveTab).toBeFocused();
    const panel = page.getByRole('tabpanel', { name: 'Selective' });
    await expect(panel.getByText('Selective VPN unavailable')).toBeVisible();

    const interval = panel.getByRole('spinbutton', { name: 'Rotation interval in seconds' });
    await expect(interval).toHaveValue('86400');
    await interval.fill('7200');
    await util.ipc.daemon.selectiveSettings.handle({
      preferredRelays: [],
      rotationIntervalSeconds: 7200,
    });
    const setInterval = util.ipc.daemon.setSelectiveRotationInterval.expect(undefined);
    await panel.getByRole('button', { name: 'Save' }).click();
    expect(await setInterval).toBe(7200);
    await expect(interval).toHaveValue('7200');

    await selectiveTab.press('Home');
    await expect(standardTab).toBeFocused();
    await expect(page.getByRole('tabpanel', { name: 'Standard' })).toBeVisible();

    const imageSizes = await app.evaluate(({ app, nativeImage }) => {
      const colors = ['red', 'green', 'yellow'];
      return colors.flatMap((standard) =>
        colors.map((selective) =>
          nativeImage
            .createFromPath(
              `${app.getAppPath()}/build/assets/images/menubar-icons/linux/shield-${standard}-${selective}.png`,
            )
            .getSize(),
        ),
      );
    });
    expect(imageSizes).toEqual(Array.from({ length: 9 }, () => ({ width: 48, height: 48 })));
  } finally {
    await util.closePage();
  }
});
