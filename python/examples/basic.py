import sys
from pathlib import Path

import rpgmasd

if len(sys.argv) != 4:
    sys.exit("Usage: python basic.py image.rpgmvp image.png converted.rpgmvp")

asset = Path(sys.argv[1]).read_bytes()
kind = rpgmasd.FileType.from_extension(".rpgmvp")
rpgmasd.validate_content(asset, kind)
plain = rpgmasd.decrypt(asset, kind)
kind.check_plain(plain)
with open(sys.argv[2], "xb") as png:
    png.write(plain)

project = rpgmasd.Decrypter()
project.set_key_from_str(rpgmasd.DEFAULT_KEY)
with open(sys.argv[3], "xb") as output:
    output.write(project.encrypt(plain))
