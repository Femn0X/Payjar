"""Tag bundled ctypes wheels for their actual build platform, not as pure Python."""
from pathlib import Path
from setuptools import Distribution, setup
from setuptools.command.bdist_wheel import bdist_wheel

native = Path(__file__).parent / "src/payjar/_native"
bundled = any((native / name).is_file() for name in (
    "libpayjar_c.so", "libpayjar_c.dylib", "payjar_c.dll"
))

class BinaryDistribution(Distribution):
    def has_ext_modules(self):
        return bundled

class PlatformWheel(bdist_wheel):
    def get_tag(self):
        python, abi, platform = super().get_tag()
        # The bundled library is loaded by ctypes and has no CPython ABI.
        return ("py3", "none", platform) if bundled else (python, abi, platform)

setup(distclass=BinaryDistribution, cmdclass={"bdist_wheel": PlatformWheel})
