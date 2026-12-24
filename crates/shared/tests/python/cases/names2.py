import logging

from hermes_cli.config_schema import RuntimeSection
[RuntimeSection.parse(value).nofile_soft_limit for value in ({}, {"nofile_soft_limit": 77}, {"nofile_soft_limit": "x"}, {"nofile_soft_limit": 0})]

import hermes_logging
q = hermes_logging._BoundedLogQueue(2)
[q.put_nowait(1), q.put_nowait(2), q.put_nowait(3), q.get(), q.get(), q.unfinished_tasks, q.empty(), q.put_nowait(None), q.get_nowait()]
