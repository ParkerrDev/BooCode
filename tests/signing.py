"""Only sign with an unambiguous, device-specific development identity."""
from datetime import datetime, timedelta, timezone
from pathlib import Path
from unittest.mock import patch
import hashlib
import plistlib
import runpy
import tempfile

installer = runpy.run_path(str(Path(__file__).resolve().parents[1] / 'bin/apple-install'))
provision = installer['provision']
app = installer['PHONE']


def digest(cert):
    return hashlib.sha1(cert).hexdigest().upper()


def profile(bundle, devices, certs, days=3):
    return plistlib.dumps(dict(Platform=['iOS'], ProvisionedDevices=devices,
                               ExpirationDate=datetime.now(timezone.utc).replace(tzinfo=None) + timedelta(days=days),
                               DeveloperCertificates=certs,
                               Entitlements={'application-identifier': 'Team.'+bundle,
                                             'com.apple.developer.team-identifier': 'Team',
                                             'get-task-allow': True}))


with tempfile.TemporaryDirectory() as tmp:
    home = Path(tmp)
    profiles = home/'Library/MobileDevice/Provisioning Profiles'
    profiles.mkdir(parents=True)
    first, second = b'first', b'second'
    ids = {digest(first), digest(second)}
    (profiles/'expired.mobileprovision').write_bytes(profile(app, ['phone'], [first], -1))
    (profiles/'other.mobileprovision').write_bytes(profile(app, ['other'], [first]))
    (profiles/'wildcard.mobileprovision').write_bytes(profile('*', ['phone'], [first]))
    exact = profiles/'exact.mobileprovision'
    exact.write_bytes(profile(app, ['phone'], [second]))
    with patch.dict(provision.__globals__, HOME=home, run=lambda *args: args[-1].read_bytes()):
        signer, path, ent = provision('phone', ids)
        assert signer == digest(second) and path == exact
        assert ent['application-identifier'] == 'Team.'+app
        exact.write_bytes(profile(app, ['phone'], [first, second]))
        _, selected, ent = provision('phone', ids, xcode_team=True)
        assert selected == exact and ent['com.apple.developer.team-identifier'] == 'Team'
        other = profiles/'different-team.mobileprovision'
        other.write_bytes(profile(app, ['phone'], [second]).replace(b'Team', b'Another'))
        try:
            provision('phone', ids, xcode_team=True)
        except SystemExit as err:
            assert 'Several development teams' in str(err)
        else:
            raise AssertionError('Xcode must require one team')
        other.unlink()
        for device, reason in [('phone', 'Several'), ('unpaired', 'No valid')]:
            try:
                provision(device, ids)
            except SystemExit as err:
                assert reason in str(err)
            else:
                raise AssertionError('Ambiguous or missing identity selected')
print('Profile expiry, device, bundle priority and duplicate identity checks passed')
