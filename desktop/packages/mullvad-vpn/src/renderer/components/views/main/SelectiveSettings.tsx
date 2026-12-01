import { ChangeEvent, MouseEvent, useCallback, useEffect, useMemo, useState } from 'react';
import styled from 'styled-components';

import {
  SelectiveRelay,
  SelectiveSettings as Settings,
} from '../../../../shared/selective-settings';
import { Button } from '../../../lib/components/button';
import { useSelector } from '../../../redux/store';

const Container = styled.div`
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding-bottom: 24px;
`;
const Row = styled.div`
  display: flex;
  align-items: center;
  gap: 8px;
`;
const Field = styled.input`
  width: 100%;
  box-sizing: border-box;
  padding: 8px;
`;
const RelaySelect = styled.select`
  min-width: 0;
  width: 100%;
  padding: 8px;
`;

const maxRotationInterval = 4_294_967_295;

function relayKey(relay: SelectiveRelay) {
  return JSON.stringify([relay.countryCode, relay.cityCode, relay.hostname]);
}

export function SelectiveSettings() {
  const relayCountries = useSelector((state) => state.settings.relayLocations);
  const [settings, setSettings] = useState<Settings>();
  const [selection, setSelection] = useState('');
  const [interval, setInterval] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const relays = useMemo(() => {
    const preferred = new Set(settings?.preferredRelays.map(relayKey));
    return relayCountries
      .flatMap((country) =>
        country.cities.flatMap((city) =>
          city.relays.map((relay) => ({
            countryCode: country.code,
            cityCode: city.code,
            hostname: relay.hostname,
            label: `${country.name} / ${city.name} / ${relay.hostname}`,
          })),
        ),
      )
      .filter((relay) => !preferred.has(relayKey(relay)));
  }, [relayCountries, settings]);

  useEffect(() => {
    let active = true;
    window.ipc.daemon.selectiveSettings().then(
      (value) => {
        if (active) {
          setSettings(value);
          setInterval(String(value.rotationIntervalSeconds));
        }
      },
      () => {
        if (active) setError('Could not load selective settings.');
      },
    );
    return () => {
      active = false;
    };
  }, []);

  const update = useCallback(async (operation: () => Promise<void>, refreshInterval = false) => {
    setBusy(true);
    setError('');
    try {
      await operation();
      const value = await window.ipc.daemon.selectiveSettings();
      setSettings(value);
      if (refreshInterval) setInterval(String(value.rotationIntervalSeconds));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : 'Could not update selective settings.');
    } finally {
      setBusy(false);
    }
  }, []);
  const addRelay = useCallback(() => {
    const relay = relays.find((item) => relayKey(item) === selection);
    if (relay) {
      const { countryCode, cityCode, hostname } = relay;
      void update(async () => {
        await window.ipc.daemon.addSelectiveRelay({ countryCode, cityCode, hostname });
        setSelection('');
      });
    }
  }, [relays, selection, update]);
  const removeRelay = useCallback(
    (event: MouseEvent<HTMLButtonElement>) => {
      const relay = settings?.preferredRelays.find(
        (item) => relayKey(item) === event.currentTarget.value,
      );
      if (relay) void update(() => window.ipc.daemon.removeSelectiveRelay(relay));
    },
    [settings, update],
  );
  const changeSelection = useCallback(
    (event: ChangeEvent<HTMLSelectElement>) => setSelection(event.currentTarget.value),
    [],
  );
  const changeInterval = useCallback(
    (event: ChangeEvent<HTMLInputElement>) => setInterval(event.currentTarget.value),
    [],
  );
  const saveInterval = useCallback(() => {
    const seconds = Number(interval);
    if (!Number.isInteger(seconds) || seconds < 1 || seconds > maxRotationInterval) {
      setError('Enter a whole number of seconds between 1 and 4,294,967,295.');
      return;
    }
    void update(() => window.ipc.daemon.setSelectiveRotationInterval(seconds), true);
  }, [interval, update]);

  return (
    <Container>
      <h2>Preferred relays</h2>
      <p>These settings are saved for when Selective VPN becomes available.</p>
      {settings?.preferredRelays.map((relay) => (
        <Row key={relayKey(relay)}>
          <span>{relay.hostname}</span>
          <Button
            width="fit"
            disabled={busy}
            aria-label={`Remove ${relay.hostname}`}
            value={relayKey(relay)}
            onClick={removeRelay}>
            <Button.Text>Remove</Button.Text>
          </Button>
        </Row>
      ))}
      <label htmlFor="selective-relay">Add a relay</label>
      <Row>
        <RelaySelect
          id="selective-relay"
          disabled={busy || !settings}
          value={selection}
          onChange={changeSelection}>
          <option value="">Select a relay</option>
          {relays.map((relay) => (
            <option key={relayKey(relay)} value={relayKey(relay)}>
              {relay.label}
            </option>
          ))}
        </RelaySelect>
        <Button width="fit" disabled={busy || !settings || !selection} onClick={addRelay}>
          <Button.Text>Add</Button.Text>
        </Button>
      </Row>
      <label htmlFor="selective-rotation">Rotation interval in seconds</label>
      <Row>
        <Field
          id="selective-rotation"
          type="number"
          min="1"
          max={maxRotationInterval}
          step="1"
          disabled={busy || !settings}
          value={interval}
          onChange={changeInterval}
        />
        <Button width="fit" disabled={busy || !settings} onClick={saveInterval}>
          <Button.Text>Save</Button.Text>
        </Button>
      </Row>
      {error && <p role="alert">{error}</p>}
    </Container>
  );
}
