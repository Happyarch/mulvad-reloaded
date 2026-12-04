import { ChangeEvent, MouseEvent, useCallback, useEffect, useMemo, useState } from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import {
  SelectiveRelay,
  SelectiveSettings as Settings,
} from '../../../../shared/selective-settings';
import { Button } from '../../../lib/components/button';
import { colors } from '../../../lib/foundations';
import { useSelector } from '../../../redux/store';

const Container = styled.div`
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding-bottom: 24px;
`;
const Section = styled.section`
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 16px;
  border-radius: 12px;
  background: ${colors.darkerBlue10Alpha40};
`;
const Heading = styled.h2`
  margin: 0;
  font-size: 16px;
  line-height: 22px;
`;
const Description = styled.p`
  margin: 0;
  color: ${colors.whiteAlpha60};
  font-size: 13px;
  line-height: 19px;
`;
const Label = styled.label`
  font-size: 13px;
  font-weight: 600;
`;
const Row = styled.div`
  display: flex;
  align-items: center;
  gap: 8px;
`;
const RelayName = styled.span`
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
  font-size: 14px;
`;
const Field = styled.input`
  min-width: 0;
  width: 100%;
  box-sizing: border-box;
  padding: 10px;
  border: 1px solid ${colors.whiteAlpha20};
  border-radius: 6px;
  background: ${colors.darkBlue};
  color: ${colors.white};
  font: inherit;
`;
const RelaySelect = styled.select`
  min-width: 0;
  width: 100%;
  padding: 10px;
  border: 1px solid ${colors.whiteAlpha20};
  border-radius: 6px;
  background: ${colors.darkBlue};
  color: ${colors.white};
  font: inherit;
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
      setError(messages.gettext('Enter a whole number of seconds between 1 and 4,294,967,295.'));
      return;
    }
    void update(() => window.ipc.daemon.setSelectiveRotationInterval(seconds), true);
  }, [interval, update]);

  return (
    <Container>
      <Section>
        <Heading>{messages.gettext('Preferred relays')}</Heading>
        <Description>
          {messages.gettext('Saved for later. These relays are not currently used.')}
        </Description>
        {settings && settings.preferredRelays.length === 0 && (
          <Description>{messages.gettext('No preferred relays added.')}</Description>
        )}
        {settings?.preferredRelays.map((relay) => (
          <Row key={relayKey(relay)}>
            <RelayName>{relay.hostname}</RelayName>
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
        <Label htmlFor="selective-relay">{messages.gettext('Add a relay')}</Label>
        <Row>
          <RelaySelect
            id="selective-relay"
            disabled={busy || !settings}
            value={selection}
            onChange={changeSelection}>
            <option value="">{messages.gettext('Select a relay')}</option>
            {relays.map((relay) => (
              <option key={relayKey(relay)} value={relayKey(relay)}>
                {relay.label}
              </option>
            ))}
          </RelaySelect>
          <Button width="fit" disabled={busy || !settings || !selection} onClick={addRelay}>
            <Button.Text>{messages.gettext('Add')}</Button.Text>
          </Button>
        </Row>
      </Section>
      <Section>
        <Heading>{messages.gettext('Rotation')}</Heading>
        <Description>
          {messages.gettext('Saved for later. Rotation is not active in this build.')}
        </Description>
        <Label htmlFor="selective-rotation">
          {messages.gettext('Rotation interval in seconds')}
        </Label>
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
            <Button.Text>{messages.gettext('Save')}</Button.Text>
          </Button>
        </Row>
      </Section>
      {error && <Description role="alert">{error}</Description>}
    </Container>
  );
}
