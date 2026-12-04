import { KeyboardEvent, useCallback, useEffect, useState } from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { Spinner } from '../../../lib/components';
import { FlexColumn } from '../../../lib/components/flex-column';
import { View } from '../../../lib/components/view';
import { colors } from '../../../lib/foundations';
import { useSelector } from '../../../redux/store';
import { isPlatform } from '../../../utils';
import { AppMainHeader } from '../../app-main-header';
import Map from '../../Map';
import NotificationArea from '../../NotificationArea';
import { ConnectionPanel } from './components';
import { SelectiveSettings } from './SelectiveSettings';

const StyledContent = styled(FlexColumn)`
  position: relative;
  overflow: hidden;
`;

const StyledMapOverlay = styled(FlexColumn)`
  position: relative;
  z-index: 1;
  max-height: 100%;
`;

const StatusIcon = styled(Spinner)`
  position: absolute;
  align-self: center;
  margin-top: 94px;
`;

const StyledNotificationArea = styled(NotificationArea)`
  position: absolute;
  left: 0;
  top: 0;
  right: 0;
`;

const StyledMain = styled.main`
  display: flex;
  flex-direction: column;
  flex: 1;
  max-height: 100%;
`;

const ContextTabs = styled.div`
  display: flex;
  padding: 8px 16px;
  gap: 8px;
`;

const ContextTab = styled.button<{ $selected: boolean }>`
  flex: 1;
  border: 0;
  border-radius: 6px;
  padding: 10px;
  background: ${({ $selected }) => ($selected ? 'rgba(255, 255, 255, 0.22)' : 'transparent')};
  color: white;
  cursor: pointer;
  font: inherit;

  &:focus-visible {
    outline: 2px solid white;
  }
`;

const SelectiveStatus = styled.div`
  flex: 1;
  min-height: 0;
  padding: 16px;
  color: ${colors.white};
  overflow-y: auto;
`;

const SelectiveHeading = styled.h1`
  margin: 0 0 12px;
  font-size: 22px;
  line-height: 28px;
`;

const SelectiveNotice = styled.div`
  padding: 16px;
  margin-bottom: 20px;
  border-radius: 12px;
  background: ${colors.darkerBlue10Alpha40};
`;

const NoticeTitle = styled.div`
  font-weight: 600;
  margin-bottom: 6px;
`;

const NoticeText = styled.p`
  margin: 0;
  color: ${colors.whiteAlpha60};
  font-size: 13px;
  line-height: 19px;

  & + & {
    margin-top: 8px;
  }
`;

export function MainView() {
  const [context, setContext] = useState<'standard' | 'selective'>('standard');
  const [selectiveReason, setSelectiveReason] = useState<string>();
  const connectedToDaemon = useSelector((state) => state.userInterface.connectedToDaemon);
  const supportsContexts = isPlatform('linux');

  useEffect(() => {
    let active = true;
    setSelectiveReason(undefined);
    if (context === 'selective' && connectedToDaemon) {
      window.ipc.daemon.selectiveStatus().then(
        (reason) => {
          if (active) setSelectiveReason(reason);
        },
        () => {
          if (active) setSelectiveReason(undefined);
        },
      );
    }
    return () => {
      active = false;
    };
  }, [context, connectedToDaemon]);
  const connection = useSelector((state) => state.connection);

  const showSpinner =
    connection.status.state === 'connecting' || connection.status.state === 'disconnecting';

  const selectStandard = useCallback(() => setContext('standard'), []);
  const selectSelective = useCallback(() => setContext('selective'), []);
  const handleContextKeys = useCallback(
    (event: KeyboardEvent<HTMLDivElement>) => {
      let next: typeof context;
      switch (event.key) {
        case 'ArrowLeft':
        case 'ArrowRight':
          next = context === 'standard' ? 'selective' : 'standard';
          break;
        case 'Home':
          next = 'standard';
          break;
        case 'End':
          next = 'selective';
          break;
        default:
          return;
      }
      event.preventDefault();
      setContext(next);
      event.currentTarget.querySelector<HTMLButtonElement>(`#${next}-context-tab`)?.focus();
    },
    [context],
  );

  return (
    <View>
      <AppMainHeader size="basedOnLoginStatus" variant="basedOnConnectionStatus">
        <AppMainHeader.AccountButton />
        <AppMainHeader.SettingsButton />
      </AppMainHeader>
      {supportsContexts && (
        <ContextTabs
          role="tablist"
          aria-label={messages.gettext('VPN context')}
          onKeyDown={handleContextKeys}>
          <ContextTab
            id="standard-context-tab"
            role="tab"
            aria-controls="standard-context-panel"
            aria-selected={context === 'standard'}
            tabIndex={context === 'standard' ? 0 : -1}
            $selected={context === 'standard'}
            onClick={selectStandard}>
            {messages.gettext('Standard')}
          </ContextTab>
          <ContextTab
            id="selective-context-tab"
            role="tab"
            aria-controls="selective-context-panel"
            aria-selected={context === 'selective'}
            tabIndex={context === 'selective' ? 0 : -1}
            $selected={context === 'selective'}
            onClick={selectSelective}>
            {messages.gettext('Selective')}
          </ContextTab>
        </ContextTabs>
      )}
      {context === 'selective' ? (
        <SelectiveStatus
          id="selective-context-panel"
          role="tabpanel"
          aria-labelledby="selective-context-tab"
          tabIndex={0}>
          <SelectiveHeading>{messages.gettext('Selective VPN')}</SelectiveHeading>
          <SelectiveNotice aria-live="polite">
            <NoticeTitle>
              {connectedToDaemon && selectiveReason
                ? messages.gettext('Unavailable in this build')
                : messages.gettext('Status unavailable')}
            </NoticeTitle>
            <NoticeText>
              {(connectedToDaemon && selectiveReason) ||
                (connectedToDaemon
                  ? messages.gettext('Could not retrieve Selective VPN status.')
                  : messages.gettext('Connect to the daemon to check Selective VPN status.'))}
            </NoticeText>
          </SelectiveNotice>
          {connectedToDaemon && <SelectiveSettings />}
        </SelectiveStatus>
      ) : (
        <StyledContent
          flexGrow={1}
          id={supportsContexts ? 'standard-context-panel' : undefined}
          role={supportsContexts ? 'tabpanel' : undefined}
          aria-labelledby={supportsContexts ? 'standard-context-tab' : undefined}>
          <Map />
          <StyledMapOverlay flexGrow={1}>
            <StyledNotificationArea />
            <StyledMain>
              {showSpinner ? <StatusIcon size="big" /> : null}

              <ConnectionPanel />
            </StyledMain>
          </StyledMapOverlay>
        </StyledContent>
      )}
    </View>
  );
}
