"""A false Pub/Sub with one subscription. It prints its port, and each line of its input is a message to deliver. It
needs `grpc` and the messages of Google, so it runs with the Python of `venv`.

With `--quick` a message that is not confirmed comes again after 1 second and not after 10."""
import json
import sys
import threading
import time
from concurrent import futures

import grpc
from google.protobuf import empty_pb2
from google.pubsub_v1 import types

WAIT = 1 if "--quick" in sys.argv else 10
change = threading.Condition()
waiting, given, done, limits = [], {}, [], []


def log(**what):
    print(json.dumps(what), file=sys.stderr, flush=True)


def deliver():
    for number, line in enumerate(sys.stdin, 1):
        event = json.loads(line)
        message = types.PubsubMessage(data=event.get("raw", json.dumps(event.get("data"))).encode(),
                                      attributes=event.get("attributes", {}), message_id=str(number))
        with change:
            waiting.append(types.ReceivedMessage(ack_id=f"ack-{number}", message=message))
            change.notify_all()


def get_subscription(request, context):
    if request.subscription.endswith("/missing"):
        context.abort(grpc.StatusCode.NOT_FOUND, "Resource not found (resource=missing).")
    if request.subscription.endswith("/closed"):
        context.abort(grpc.StatusCode.PERMISSION_DENIED, "User not authorized to perform this action.")
    return types.Subscription(name=request.subscription, topic="projects/project-1/topics/chat", ack_deadline_seconds=10)


def confirm(acks):
    with change:
        for ack in acks:
            given.pop(ack, None)
            done.append(ack)
            log(ack=ack)


def modify(acks, seconds):
    with change:
        for ack, wait in zip(acks, seconds):
            log(modify=ack, seconds=wait) if not wait else None
            if wait and ack in given:
                given[ack][1] = time.monotonic() + wait
            elif ack in given:
                waiting.append(given.pop(ack)[0])
        change.notify_all()


def stream(requests, context):
    first = next(requests)
    log(stream=first.subscription, messages=first.max_outstanding_messages, bytes=first.max_outstanding_bytes)
    if first.subscription.endswith("/closed"):
        context.abort(grpc.StatusCode.PERMISSION_DENIED, "User not authorized to perform this action.")
    ends = threading.Event()
    context.add_callback(lambda: (ends.set(), wake()))

    def wake():
        with change:
            change.notify_all()

    def listen():
        try:
            for request in requests:
                confirm(request.ack_ids)
                modify(request.modify_deadline_ack_ids, request.modify_deadline_seconds)
        except grpc.RpcError:
            pass

    threading.Thread(target=listen, daemon=True).start()
    while not ends.is_set():
        with change:
            now = time.monotonic()
            for ack in [ack for ack, (_, end) in given.items() if end < now]:
                waiting.append(given.pop(ack)[0])
            if not waiting:
                change.wait(0.5)
                continue
            message = waiting.pop(0)
            given[message.ack_id] = [message, now + WAIT]
        yield types.StreamingPullResponse(received_messages=[message])


def acknowledge(request, _):
    confirm(request.ack_ids)
    return empty_pb2.Empty()


def modify_deadline(request, _):
    modify(request.ack_ids, [request.ack_deadline_seconds] * len(request.ack_ids))
    return empty_pb2.Empty()


def unary(function, kind, answer):
    return grpc.unary_unary_rpc_method_handler(function, kind.deserialize, answer)


server = grpc.server(futures.ThreadPoolExecutor(20))
server.add_generic_rpc_handlers([grpc.method_handlers_generic_handler("google.pubsub.v1.Subscriber", {
    "GetSubscription": unary(get_subscription, types.GetSubscriptionRequest, types.Subscription.serialize),
    "Acknowledge": unary(acknowledge, types.AcknowledgeRequest, empty_pb2.Empty.SerializeToString),
    "ModifyAckDeadline": unary(modify_deadline, types.ModifyAckDeadlineRequest, empty_pb2.Empty.SerializeToString),
    "StreamingPull": grpc.stream_stream_rpc_method_handler(
        stream, types.StreamingPullRequest.deserialize, types.StreamingPullResponse.serialize)})])
print(json.dumps({"port": server.add_insecure_port("127.0.0.1:0")}), flush=True)
server.start()
deliver()
server.stop(0)
