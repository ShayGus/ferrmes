import small_agent


def reset_reused_thread_state():
    small_agent.KEPT.__dict__.clear()
