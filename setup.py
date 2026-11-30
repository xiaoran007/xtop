from setuptools import setup
from setuptools.command.bdist_wheel import bdist_wheel


class BinaryWheel(bdist_wheel):
    def get_tag(self):
        # The bundled Rust executable is platform-specific and uses no Python ABI.
        _, _, platform = super().get_tag()
        return "py3", "none", platform


setup(cmdclass={"bdist_wheel": BinaryWheel})
