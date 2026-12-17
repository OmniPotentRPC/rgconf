# Copyright 2023--present rgconf developers
import importlib.util

project = "rgconf"
copyright = "2023--present rgconf developers"
author = "rgconf developers"
release = "0.4.0"
extensions = []
if importlib.util.find_spec("sphinx_sitemap"):
    extensions.append("sphinx_sitemap")
    sitemap_url_scheme = "{link}"
templates_path = ["_templates"]
exclude_patterns = []
html_theme = "alabaster"
html_title = "rgconf 0.4.0"
html_baseurl = "https://rgconf.rgoswami.me/"
html_extra_path = [".nojekyll", "robots.txt", "../llms.txt", "../llms-full.txt"]
