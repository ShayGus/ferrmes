"""A false Pub/Sub with one subscription. It prints its port, and each line of its input is a message to deliver. It
needs `grpc` and the messages of Google, so it runs with the Python of `venv`. As the real one, it answers gRPC and HTTP on
the same port.

With `--quick` a message that is not confirmed comes again after 1 second and not after 10."""
import base64
import json
import socket
import sys
import threading
import time
from concurrent import futures
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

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


class Refused(Exception):
    """Stops a request over HTTP, as `abort` does for gRPC."""

    def abort(self, code, text):
        raise Refused(code, text)


class Web(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_any(self):
        given = json.loads(self.rfile.read(int(self.headers.get("content-length", 0))) or b"{}")
        name, _, work = self.path.partition("?")[0].removeprefix("/v1/").partition(":")
        status = 200
        try:
            answer = self.answer(work, types.GetSubscriptionRequest(subscription=name), given)
        except Refused as error:
            code, text = error.args
            status = {"NOT_FOUND": 404, "PERMISSION_DENIED": 403}[code.name]
            answer = {"error": {"code": status, "message": text, "status": code.name}}
        body = json.dumps(answer).encode()
        self.send_response(status)
        self.send_header("content-type", "application/json; charset=UTF-8")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def answer(self, work, name, given):
        found = get_subscription(name, Refused())
        match work:
            case "": return types.Subscription.to_dict(found, use_integers_for_enums=False, preserving_proto_field_name=False)
            case "acknowledge": confirm(given["ackIds"])
            case "modifyAckDeadline": modify(given["ackIds"], [given["ackDeadlineSeconds"]] * len(given["ackIds"]))
            case "pull": return {"receivedMessages": [*self.pull(given["maxMessages"], time.monotonic() + 3)]}
        return {}

    def pull(self, most, end):
        with change:
            while not waiting and time.monotonic() < end:
                change.wait(0.5)
            for message in waiting[:most]:
                waiting.remove(message)
                given[message.ack_id] = [message, time.monotonic() + WAIT]
                yield {"ackId": message.ack_id, "message": {
                    "data": base64.b64encode(message.message.data).decode(), "messageId": message.message.message_id,
                    "attributes": dict(message.message.attributes)}}

    def log_message(self, *_):
        pass

    do_GET = do_POST = do_any


def copy(source, target):
    try:
        while data := source.recv(65536):
            target.sendall(data)
        target.shutdown(socket.SHUT_WR)
    except OSError:
        pass


def pass_on(person, ports):
    """Gives a connection to the server for its language. gRPC starts with these letters."""
    person.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    server = socket.create_connection(("127.0.0.1", ports[person.recv(3, socket.MSG_PEEK) == b"PRI"]))
    threading.Thread(target=copy, args=(person, server), daemon=True).start()
    copy(server, person)


def listen(door, ports):
    while True:
        threading.Thread(target=pass_on, args=(door.accept()[0], ports), daemon=True).start()


server = grpc.server(futures.ThreadPoolExecutor(20))
server.add_generic_rpc_handlers([grpc.method_handlers_generic_handler("google.pubsub.v1.Subscriber", {
    "GetSubscription": unary(get_subscription, types.GetSubscriptionRequest, types.Subscription.serialize),
    "Acknowledge": unary(acknowledge, types.AcknowledgeRequest, empty_pb2.Empty.SerializeToString),
    "ModifyAckDeadline": unary(modify_deadline, types.ModifyAckDeadlineRequest, empty_pb2.Empty.SerializeToString),
    "StreamingPull": grpc.stream_stream_rpc_method_handler(
        stream, types.StreamingPullRequest.deserialize, types.StreamingPullResponse.serialize)})])
web = ThreadingHTTPServer(("127.0.0.1", 0), Web)
threading.Thread(target=web.serve_forever, daemon=True).start()
door = socket.create_server(("127.0.0.1", 0))
ports = {True: server.add_insecure_port("127.0.0.1:0"), False: web.server_port}
server.start()
threading.Thread(target=listen, args=(door, ports), daemon=True).start()
print(json.dumps({"port": door.getsockname()[1]}), flush=True)
deliver()
server.stop(0)
