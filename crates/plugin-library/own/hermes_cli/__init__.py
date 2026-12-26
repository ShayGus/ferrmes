# Hermes reads it from `install-stamp.json`. Its packages come with this file, and an installation from the source writes it
# too, so an installed v1.0.8 has this value here. Only a checkout that nobody installed has "0.0.0".
__version__ = "1.0.8"
