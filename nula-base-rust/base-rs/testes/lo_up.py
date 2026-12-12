import socket, fcntl, struct
s=socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
ifr=struct.pack('16sh', b'lo', 0); r=fcntl.ioctl(s, 0x8913, ifr); fl=struct.unpack('16sh', r)[1]
fcntl.ioctl(s, 0x8914, struct.pack('16sh', b'lo', fl|1))
