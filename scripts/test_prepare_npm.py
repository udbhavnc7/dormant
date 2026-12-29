import hashlib
import importlib.util
import io
from pathlib import Path
import tarfile
import unittest
import zipfile

spec = importlib.util.spec_from_file_location('prepare_npm', Path(__file__).with_name('prepare_npm.py'))
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class BinaryPackagingTests(unittest.TestCase):
    def item(self, data, extension):
        return {'archive': 'release' + extension, 'member': 'release/dormant',
                'sha256': hashlib.sha256(data).hexdigest()}

    def test_zip_reads_only_the_exact_binary_and_checks_checksum(self):
        buffer = io.BytesIO()
        with zipfile.ZipFile(buffer, 'w') as archive:
            archive.writestr('release/dormant', b'binary fixture')
            archive.writestr('../outside', b'never extracted')
        data = buffer.getvalue()
        item = self.item(data, '.zip')
        self.assertEqual(module.binary_bytes(data, item), b'binary fixture')
        with self.assertRaisesRegex(ValueError, 'checksum mismatch'):
            module.binary_bytes(data + b'changed', item)
        item['member'] = 'release/missing'
        with self.assertRaises(KeyError):
            module.binary_bytes(data, item)

    def test_tar_reads_regular_binary_and_refuses_links(self):
        for symbolic in [False, True]:
            buffer = io.BytesIO()
            with tarfile.open(fileobj=buffer, mode='w:gz') as archive:
                member = tarfile.TarInfo('release/dormant')
                if symbolic:
                    member.type = tarfile.SYMTYPE
                    member.linkname = '/outside'
                    archive.addfile(member)
                else:
                    member.size = 4
                    archive.addfile(member, io.BytesIO(b'demo'))
            data = buffer.getvalue()
            item = self.item(data, '.tar.gz')
            if symbolic:
                with self.assertRaisesRegex(ValueError, 'Invalid binary'):
                    module.binary_bytes(data, item)
            else:
                self.assertEqual(module.binary_bytes(data, item), b'demo')


if __name__ == '__main__':
    unittest.main()
